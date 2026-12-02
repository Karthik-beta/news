using Windows.ApplicationModel;
using Windows.Storage;

namespace NewsBoard.Desktop;

/// <summary>
/// Asks Windows once to start Board at sign-in (ADR 0019 section 12, item 2). The package ships its StartupTask
/// disabled; this calls <c>RequestEnableAsync</c> the first time Board runs and records that it did, so a later
/// "disabled" in Windows Settings (DisabledByUser, DisabledByPolicy) is never fought. Packaged runs only.
/// </summary>
internal static class StartAtSignIn
{
    private const string TaskId = "BoardAtSignIn";
    private const string Key = "start-at-sign-in-asked";

    /// <summary>Does the one-time request. A failure leaves no record, so the next start tries again; it never stops Board.</summary>
    public static async Task AskOnceAsync()
    {
#pragma warning disable CA1031 // Start at sign-in is a convenience: whatever goes wrong, Board carries on.
        try
        {
            var values = ApplicationData.Current.LocalSettings.Values;
            if (values.ContainsKey(Key))
            {
                return;
            }

            var task = await StartupTask.GetAsync(TaskId);
            if (task.State == StartupTaskState.Disabled)
            {
                await task.RequestEnableAsync();
            }

            values[Key] = "1";
        }
        catch (Exception)
        {
            // Nothing to show: Karthik can turn it on in Windows Settings, Apps, Startup.
        }
#pragma warning restore CA1031
    }
}
