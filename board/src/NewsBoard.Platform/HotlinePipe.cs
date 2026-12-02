using System.ComponentModel;
using System.IO.Pipes;
using System.Runtime.InteropServices;
using System.Security.Principal;
using Microsoft.Win32.SafeHandles;

namespace NewsBoard.Platform;

/// <summary>
/// Opens the Hotline and checks who serves it before anything is sent (ADR 0019 section 6.3): the server's image is
/// the installed <c>%ProgramFiles%\News\news.exe</c>, it runs in session 0, and it is the process the SCM reports
/// for <c>NewsBureau</c>. The server's process handle is held for the life of the connection, so its pid cannot be
/// reused under it. The pipe is opened at identification level only.
/// </summary>
public static class HotlinePipe
{
    /// <summary>The Bureau's pipe. Release builds compile it as this constant and accept no other.</summary>
    public const string Name = "news-hotline";

    private const string ServiceName = "NewsBureau";

    /// <summary>Connects to <paramref name="pipeName"/> and refuses it, with nothing written, unless the server checks out.</summary>
    public static Task<Stream> ConnectAsync(string pipeName, CancellationToken cancellationToken) =>
        OpenAsync(pipeName, Verify, cancellationToken);

#if FIXTURE
    /// <summary>The Fixture configuration only (ADR 0019 section 6.5): connects to a fake Bureau with no server check.</summary>
    public static Task<Stream> ConnectUncheckedAsync(string pipeName, CancellationToken cancellationToken) =>
        OpenAsync(pipeName, _ => null, cancellationToken);
#endif

    private static async Task<Stream> OpenAsync(string pipeName, Func<SafePipeHandle, SafeProcessHandle?> check, CancellationToken cancellationToken)
    {
#pragma warning disable CA2000 // The pipe and the server handle move into the returned HeldPipe, or are disposed here.
        var pipe = new NamedPipeClientStream(".", pipeName, PipeDirection.InOut, PipeOptions.Asynchronous, TokenImpersonationLevel.Identification);
        try
        {
            await pipe.ConnectAsync(2000, cancellationToken).ConfigureAwait(false);
            return new HeldPipe(pipe, check(pipe.SafePipeHandle));
        }
        catch
        {
            await pipe.DisposeAsync().ConfigureAwait(false);
            throw;
        }
#pragma warning restore CA2000
    }

    private static SafeProcessHandle Verify(SafePipeHandle pipe)
    {
        if (!NativeMethods.GetNamedPipeServerProcessId(pipe, out var pid))
        {
            throw Refused("Windows did not say which process serves the pipe", Marshal.GetLastPInvokeError());
        }

        var process = NativeMethods.OpenProcess(NativeMethods.ProcessQueryLimitedInformation, false, pid);
        if (process.IsInvalid)
        {
            var error = Marshal.GetLastPInvokeError();
            process.Dispose();
            throw Refused("Board cannot open the process serving the pipe", error);
        }

        try
        {
            var expected = Path.Combine(ProgramFiles(), "News", "news.exe");
            var image = ImagePath(process);
            if (!string.Equals(image, expected, StringComparison.OrdinalIgnoreCase))
            {
                throw Refused("the pipe is served by " + image + ", not " + expected, 0);
            }

            if (!NativeMethods.ProcessIdToSessionId(pid, out var session) || session != 0)
            {
                throw Refused("the pipe is not served by a Windows service (session 0)", 0);
            }

            if (ServicePid() != pid)
            {
                throw Refused("the pipe is not served by the NewsBureau service", 0);
            }

            return process;
        }
        catch
        {
            process.Dispose();
            throw;
        }
    }

    private static unsafe string ImagePath(SafeProcessHandle process)
    {
        var buffer = new char[32768];
        var size = (uint)buffer.Length;
        fixed (char* start = buffer)
        {
            if (!NativeMethods.QueryFullProcessImageName(process, 0, start, ref size))
            {
                throw Refused("Board cannot read the server's image path", Marshal.GetLastPInvokeError());
            }
        }

        return new string(buffer, 0, (int)size);
    }

    internal static string ProgramFiles()
    {
        // From the known-folder API, never the environment, which any process running as Karthik can change.
        var result = NativeMethods.SHGetKnownFolderPath(NativeMethods.FolderProgramFiles, 0, 0, out var path);
        try
        {
            Marshal.ThrowExceptionForHR(result);
            return Marshal.PtrToStringUni(path) ?? throw Refused("Windows returned no Program Files folder", 0);
        }
        finally
        {
            Marshal.FreeCoTaskMem(path);
        }
    }

    private static uint ServicePid()
    {
        var manager = NativeMethods.OpenSCManager(null, null, NativeMethods.ScManagerConnect);
        if (manager == 0)
        {
            throw Refused("Board cannot ask the service manager about NewsBureau", Marshal.GetLastPInvokeError());
        }

        try
        {
            var service = NativeMethods.OpenService(manager, ServiceName, NativeMethods.ServiceQueryStatus);
            if (service == 0)
            {
                throw Refused("the NewsBureau service is not installed", Marshal.GetLastPInvokeError());
            }

            try
            {
                return NativeMethods.QueryServiceStatusEx(
                    service, NativeMethods.ScStatusProcessInfo, out var status, (uint)Marshal.SizeOf<ServiceStatusProcess>(), out _)
                    ? status.ProcessId
                    : throw Refused("Board cannot read the NewsBureau service's state", Marshal.GetLastPInvokeError());
            }
            finally
            {
                NativeMethods.CloseServiceHandle(service);
            }
        }
        finally
        {
            NativeMethods.CloseServiceHandle(manager);
        }
    }

    private static IOException Refused(string why, int win32Error) =>
        new("Board did not trust the Hotline: " + why + ".", win32Error == 0 ? null : new Win32Exception(win32Error));

    /// <summary>The pipe, owning the verified server's process handle for as long as the pipe is open.</summary>
    private sealed class HeldPipe(NamedPipeClientStream pipe, SafeProcessHandle? server) : Stream
    {
        public override bool CanRead => pipe.CanRead;

        public override bool CanSeek => false;

        public override bool CanWrite => pipe.CanWrite;

        public override long Length => throw new NotSupportedException();

        public override long Position
        {
            get => throw new NotSupportedException();
            set => throw new NotSupportedException();
        }

        public override void Flush() => pipe.Flush();

        public override Task FlushAsync(CancellationToken cancellationToken) => pipe.FlushAsync(cancellationToken);

        public override int Read(byte[] buffer, int offset, int count) => pipe.Read(buffer, offset, count);

        public override ValueTask<int> ReadAsync(Memory<byte> buffer, CancellationToken cancellationToken = default) =>
            pipe.ReadAsync(buffer, cancellationToken);

        public override void Write(byte[] buffer, int offset, int count) => pipe.Write(buffer, offset, count);

        public override ValueTask WriteAsync(ReadOnlyMemory<byte> buffer, CancellationToken cancellationToken = default) =>
            pipe.WriteAsync(buffer, cancellationToken);

        public override long Seek(long offset, SeekOrigin origin) => throw new NotSupportedException();

        public override void SetLength(long value) => throw new NotSupportedException();

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                pipe.Dispose();
                server?.Dispose();
            }

            base.Dispose(disposing);
        }
    }
}
