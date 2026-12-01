// Native AOT (ADR 0019 section 6.5): a collection or item bound from XAML crosses the WinRT boundary and needs a
// CsWinRT-generated vtable, or it fails at run time (the spike's E_INVALIDARG). Types defined in this project take
// [WinRT.GeneratedWinRTExposedType]; types from NewsBoard.Core (no WinRT reference, built on Linux) are named here.
// Add every Core type a screen binds as ItemsSource or as a list item.
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Desk.InboxRows))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Desk.InboxRow))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.RunRow))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.StepRow))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.AiCallRow))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.LogRow))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.PresetRow))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.ArgField))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.FormQuestion))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.SourceRow))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.UsageBar))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.UsageRow))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.LabelSet))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.HomeVersionRow))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.CredentialRow))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.DockerRow))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.SettingRow))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.ScheduleRow))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.NotifyRow))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Shell.ServiceLogRow))]
