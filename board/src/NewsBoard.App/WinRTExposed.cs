// Native AOT (ADR 0019 section 6.5): a collection or item bound from XAML crosses the WinRT boundary and needs a
// CsWinRT-generated vtable, or it fails at run time (the spike's E_INVALIDARG). Types defined in this project take
// [WinRT.GeneratedWinRTExposedType]; types from NewsBoard.Core (no WinRT reference, built on Linux) are named here.
// Add every Core type a screen binds as ItemsSource or as a list item.
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Desk.InboxRows))]
[assembly: WinRT.GeneratedWinRTExposedExternalType(typeof(NewsBoard.Core.Desk.InboxRow))]
