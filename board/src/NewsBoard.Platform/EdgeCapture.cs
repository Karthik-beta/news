using System.Buffers;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.Net.WebSockets;
using System.Runtime.InteropServices;
using System.Text.Json;
using Microsoft.Win32.SafeHandles;

namespace NewsBoard.Platform;

/// <summary>One screenshot to take: the page at a browser size and colour scheme.</summary>
/// <param name="Theme"><c>light</c> or <c>dark</c>: the scheme the page sees in <c>prefers-color-scheme</c>.</param>
/// <param name="Width">The browser's width, in pixels.</param>
/// <param name="Height">The browser's height, in pixels.</param>
/// <param name="Url">The page.</param>
public sealed record EdgeView(string Theme, int Width, int Height, Uri Url);

/// <summary>A screenshot and what the server said in the load it shows.</summary>
/// <param name="Header">The response's <c>X-News-Preview</c>, or null when it had none or was not a 200.</param>
/// <param name="Png">The PNG.</param>
public sealed record EdgeShot(string? Header, ReadOnlyMemory<byte> Png);

/// <summary>
/// Screenshots of a page on this computer by a headless Microsoft Edge that Board starts, drives over its DevTools
/// WebSocket (127.0.0.1, a port Edge picks) and closes (ADR 0005 and 0010: Board takes the home preview's screenshots).
/// Out of process, so no browser runs inside Board and Board's Hotline pipe is never near page code. Edge is part of
/// Windows 11. One browser takes every view; the size and the colour scheme are set per view by DevTools, because
/// <c>--window-size</c> cannot go below about 500 pixels wide. The header is read from the same load that is
/// photographed, so a screenshot and its <c>X-News-Preview</c> cannot come from different drafts.
/// </summary>
public static class EdgeCapture
{
    private static readonly TimeSpan StartWait = TimeSpan.FromSeconds(20);
    private static readonly TimeSpan PerView = TimeSpan.FromSeconds(25);
    private const string HeaderName = "X-News-Preview";

    /// <summary>
    /// One screenshot per view, in order. Throws <see cref="IOException"/> (no Edge, the page not answering, Edge
    /// misbehaving) or <see cref="TimeoutException"/>; the browser is closed whatever happens.
    /// </summary>
    public static async Task<IReadOnlyList<EdgeShot>> TakeAsync(IReadOnlyList<EdgeView> views, CancellationToken cancellationToken)
    {
        using var limit = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
        var budget = StartWait + (PerView * views.Count);
        limit.CancelAfter(budget);
        var profile = Path.Combine(Path.GetTempPath(), "news-board-preview-" + Guid.NewGuid().ToString("N"));
        Process? edge = null;
        try
        {
            edge = Start(FindEdge(), profile);
            // Edge dies with Board: a job object that kills what is in it when its last handle closes, which Windows does
            // when Board exits or crashes. (Edge's own children are born after this, a moment after it starts.)
            using var job = KillWithBoard(edge);
            var (port, path) = await WaitForPortAsync(edge, Path.Combine(profile, "DevToolsActivePort"), limit.Token);
            using var socket = new ClientWebSocket();
            await socket.ConnectAsync(new Uri("ws://127.0.0.1:" + port.ToString(CultureInfo.InvariantCulture) + path), limit.Token);
            var devtools = new DevTools(socket);
            var shots = new List<EdgeShot>();
            foreach (var view in views)
            {
                shots.Add(await ShootOneAsync(devtools, view, limit.Token));
            }

            return shots;
        }
        catch (OperationCanceledException) when (!cancellationToken.IsCancellationRequested)
        {
            throw new TimeoutException("Microsoft Edge took longer than " + ((int)budget.TotalSeconds).ToString(CultureInfo.InvariantCulture) + " seconds.");
        }
        catch (Exception e) when (cancellationToken.IsCancellationRequested && e is WebSocketException or IOException or ObjectDisposedException)
        {
            // The socket reports its own end when the caller cancels; to the caller that is the cancel it asked for.
            throw new OperationCanceledException(cancellationToken);
        }
        catch (Exception e) when (e is Win32Exception or WebSocketException or JsonException or KeyNotFoundException
            or InvalidOperationException or FormatException or ObjectDisposedException)
        {
            throw new IOException("Microsoft Edge failed: " + e.Message, e);
        }
        finally
        {
            await CleanUpAsync(edge, profile);
        }
    }

    private static string FindEdge()
    {
        foreach (var folder in (Environment.SpecialFolder[])[Environment.SpecialFolder.ProgramFilesX86, Environment.SpecialFolder.ProgramFiles])
        {
            var path = Path.Combine(Environment.GetFolderPath(folder), "Microsoft", "Edge", "Application", "msedge.exe");
            if (File.Exists(path))
            {
                return path;
            }
        }

        throw new IOException("Microsoft Edge is not installed.");
    }

    private static Process Start(string edge, string profile)
    {
        var start = new ProcessStartInfo(edge) { UseShellExecute = false, CreateNoWindow = true };
        foreach (var arg in (string[])[
            "--headless=new", "--disable-gpu", "--no-first-run", "--no-default-browser-check", "--disable-extensions", "--disable-sync",
            "--remote-debugging-port=0", "--user-data-dir=" + profile, "about:blank"])
        {
            start.ArgumentList.Add(arg);
        }

        return Process.Start(start) ?? throw new IOException("Microsoft Edge did not start.");
    }

    private static SafeFileHandle KillWithBoard(Process edge)
    {
        var job = NativeMethods.CreateJobObject(0, 0);
        try
        {
            var limits = new JobObjectExtendedLimitInformation();
            limits.BasicLimitInformation.LimitFlags = NativeMethods.JobObjectLimitKillOnJobClose;
            if (job.IsInvalid
                || !NativeMethods.SetInformationJobObject(job, NativeMethods.JobObjectExtendedLimitInformationClass, in limits, (uint)Marshal.SizeOf<JobObjectExtendedLimitInformation>())
                || !NativeMethods.AssignProcessToJobObject(job, edge.SafeHandle))
            {
                throw new IOException("Board could not tie Microsoft Edge to itself (Windows error " + Marshal.GetLastWin32Error().ToString(CultureInfo.InvariantCulture) + ").");
            }

            return job;
        }
        catch
        {
            job.Dispose();
            throw;
        }
    }

    // Edge writes the port and the browser's WebSocket path to <profile>/DevToolsActivePort once it listens.
    private static async Task<(int Port, string Path)> WaitForPortAsync(Process edge, string file, CancellationToken cancellationToken)
    {
        while (true)
        {
            if (edge.HasExited)
            {
                throw new IOException("Microsoft Edge closed before it was ready.");
            }

            try
            {
                var lines = await File.ReadAllLinesAsync(file, cancellationToken);
                if (lines.Length >= 2 && int.TryParse(lines[0], NumberStyles.None, CultureInfo.InvariantCulture, out var port))
                {
                    return (port, lines[1]);
                }
            }
            catch (IOException)
            {
                // Not written yet, or being written.
            }

            await Task.Delay(50, cancellationToken);
        }
    }

    private static async Task<EdgeShot> ShootOneAsync(DevTools devtools, EdgeView view, CancellationToken cancellationToken)
    {
        var session = "";
        var loaded = false;
        var seen = false;
        string? header = null;

        // The page's own load: its document response (the header) and the end of its load.
        void Watch(JsonElement message)
        {
            if (Text(message, "sessionId") != session)
            {
                return;
            }

            var method = Text(message, "method");
            if (method == "Page.loadEventFired")
            {
                loaded = true;
            }
            else if (method == "Network.responseReceived" && !seen)
            {
                var args = message.GetProperty("params");
                if (Text(args, "type") == "Document")
                {
                    seen = true;
                    var response = args.GetProperty("response");
                    header = response.GetProperty("status").GetDouble() == 200 ? HeaderOf(response.GetProperty("headers")) : null;
                }
            }
        }

        var created = await devtools.CallAsync("Target.createTarget", null, w => w.WriteString("url", "about:blank"), null, cancellationToken);
        var target = created.GetProperty("targetId").GetString()!;
        var attached = await devtools.CallAsync("Target.attachToTarget", null, w =>
        {
            w.WriteString("targetId", target);
            w.WriteBoolean("flatten", true);
        }, null, cancellationToken);
        session = attached.GetProperty("sessionId").GetString()!;

        await devtools.CallAsync("Page.enable", session, null, Watch, cancellationToken);
        await devtools.CallAsync("Network.enable", session, null, Watch, cancellationToken);
        await devtools.CallAsync("Emulation.setDeviceMetricsOverride", session, w =>
        {
            w.WriteNumber("width", view.Width);
            w.WriteNumber("height", view.Height);
            w.WriteNumber("deviceScaleFactor", 1);
            w.WriteBoolean("mobile", false);
        }, Watch, cancellationToken);
        await devtools.CallAsync("Emulation.setEmulatedMedia", session, w =>
        {
            w.WriteStartArray("features");
            w.WriteStartObject();
            w.WriteString("name", "prefers-color-scheme");
            w.WriteString("value", view.Theme);
            w.WriteEndObject();
            w.WriteEndArray();
        }, Watch, cancellationToken);
        var navigated = await devtools.CallAsync("Page.navigate", session, w => w.WriteString("url", view.Url.AbsoluteUri), Watch, cancellationToken);
        if (navigated.TryGetProperty("errorText", out var failure))
        {
            throw new IOException("the preview server did not answer (" + failure.GetString() + ").");
        }

        while (!loaded)
        {
            Watch(await devtools.ReceiveAsync(cancellationToken));
        }

        // Web fonts in, so the shot is of the page as a reader sees it.
        await devtools.CallAsync("Runtime.evaluate", session, w =>
        {
            w.WriteString("expression", "document.fonts.ready.then(() => true)");
            w.WriteBoolean("awaitPromise", true);
        }, Watch, cancellationToken);
        var shot = await devtools.CallAsync("Page.captureScreenshot", session, w => w.WriteString("format", "png"), Watch, cancellationToken);
        return new EdgeShot(header, Convert.FromBase64String(shot.GetProperty("data").GetString()!));
    }

    private static string? HeaderOf(JsonElement headers)
    {
        foreach (var header in headers.EnumerateObject())
        {
            if (string.Equals(header.Name, HeaderName, StringComparison.OrdinalIgnoreCase) && header.Value.ValueKind == JsonValueKind.String)
            {
                return header.Value.GetString();
            }
        }

        return null;
    }

    private static string? Text(JsonElement message, string name) =>
        message.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String ? value.GetString() : null;

    private static async Task CleanUpAsync(Process? edge, string profile)
    {
        try
        {
            if (edge is { HasExited: false })
            {
                edge.Kill(entireProcessTree: true);
                await edge.WaitForExitAsync(CancellationToken.None);
            }
        }
        catch (Exception e) when (e is InvalidOperationException or Win32Exception)
        {
            // Already gone.
        }
        finally
        {
            edge?.Dispose();
        }

        // Edge lets go of its profile a moment after it exits.
        for (var attempt = 0; attempt < 10 && Directory.Exists(profile); attempt++)
        {
            try
            {
                Directory.Delete(profile, recursive: true);
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException)
            {
                await Task.Delay(200, CancellationToken.None);
            }
        }
    }

    /// <summary>The DevTools protocol over one WebSocket: a request, its answer, and the events that arrive between.</summary>
    private sealed class DevTools(ClientWebSocket socket)
    {
        private int _id;

        /// <summary>Sends a command and returns its <c>result</c>, handing each event that arrives meanwhile to <paramref name="onEvent"/>.</summary>
        internal async Task<JsonElement> CallAsync(string method, string? session, Action<Utf8JsonWriter>? parameters, Action<JsonElement>? onEvent, CancellationToken cancellationToken)
        {
            var id = ++_id;
            var request = new ArrayBufferWriter<byte>();
            using (var writer = new Utf8JsonWriter(request))
            {
                writer.WriteStartObject();
                writer.WriteNumber("id", id);
                writer.WriteString("method", method);
                if (session is not null)
                {
                    writer.WriteString("sessionId", session);
                }

                writer.WriteStartObject("params");
                parameters?.Invoke(writer);
                writer.WriteEndObject();
                writer.WriteEndObject();
            }

            await socket.SendAsync(request.WrittenMemory, WebSocketMessageType.Text, true, cancellationToken);
            while (true)
            {
                var message = await ReceiveAsync(cancellationToken);
                if (message.TryGetProperty("id", out var answered) && answered.GetInt32() == id)
                {
                    if (message.TryGetProperty("error", out var error))
                    {
                        throw new IOException("Edge refused " + method + ": " + (Text(error, "message") ?? "no reason given") + ".");
                    }

                    return message.GetProperty("result");
                }

                onEvent?.Invoke(message);
            }
        }

        /// <summary>The next message, whole.</summary>
        internal async Task<JsonElement> ReceiveAsync(CancellationToken cancellationToken)
        {
            var buffer = new ArrayBufferWriter<byte>();
            while (true)
            {
                var received = await socket.ReceiveAsync(buffer.GetMemory(16384), cancellationToken);
                if (received.MessageType == WebSocketMessageType.Close)
                {
                    throw new IOException("Microsoft Edge closed the connection.");
                }

                buffer.Advance(received.Count);
                if (received.EndOfMessage)
                {
                    break;
                }
            }

            using var document = JsonDocument.Parse(buffer.WrittenMemory);
            return document.RootElement.Clone();
        }
    }
}
