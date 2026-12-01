using System.Globalization;
using NewsBoard.Core;
using NewsBoard.Platform;

namespace NewsBoard.Desktop;

/// <summary>
/// Crash reports (ADR 0019 section 4): the exception's type, message and stack, redacted like the service log,
/// under <c>LocalState\crashes\</c> (unpackaged: <c>%LOCALAPPDATA%\NewsBoard\crashes\</c>). Never a memory dump.
/// </summary>
internal static class CrashLog
{
    /// <summary>Writes a report and returns its path, or why it could not be written.</summary>
    public static string Write(Exception exception)
    {
        try
        {
            var folder = Path.Combine(LocalState(), "crashes");
            Directory.CreateDirectory(folder);
            var path = Path.Combine(folder, string.Create(CultureInfo.InvariantCulture, $"crash-{DateTime.UtcNow:yyyyMMdd'T'HHmmss'Z'}.txt"));
            File.WriteAllText(path, Redact.Text(exception.ToString()));
            return path;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return "(the crash report could not be written: " + e.Message + ")";
        }
    }

    /// <summary>Where Board keeps its own files.</summary>
    public static string LocalState() =>
        AppPackage.IsPackaged
            ? Windows.Storage.ApplicationData.Current.LocalFolder.Path
            : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "NewsBoard");
}
