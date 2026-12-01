using System;
using System.Diagnostics;
using System.IO;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace BoardSpike;

public sealed partial class MainWindow : Window
{
    public MainWindow()
    {
        InitializeComponent();
        ContentFrame.Navigate(typeof(HomePage));

        // `--measure <file>`: write "<firstFrameMs> <activatedMs> <workingSet> <privateBytes>" and exit (CI only).
        var args = Environment.GetCommandLineArgs();
        var i = Array.IndexOf(args, "--measure");
        if (i < 0 || i + 1 >= args.Length) return;
        var outPath = args[i + 1];
        double activatedMs = -1;
        Activated += (_, _) => { if (activatedMs < 0) activatedMs = SinceStart(); };
        EventHandler<object>? onFrame = null;
        onFrame = (_, _) =>
        {
            CompositionTarget.Rendering -= onFrame;
            var firstFrameMs = SinceStart();
            DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low,
                () => File.WriteAllText(outPath + ".diag.txt", Diagnostics()));
            _ = Task.Run(async () =>
            {
                await Task.Delay(5000); // idle, then sample memory
                var p = Process.GetCurrentProcess();
                File.WriteAllText(outPath, $"{firstFrameMs:F0} {activatedMs:F0} {p.WorkingSet64} {p.PrivateMemorySize64}");
                Environment.Exit(0);
            });
        };
        CompositionTarget.Rendering += onFrame;
    }

    // Design-rule checks: resource key types, the ListViewItemPresenter property, and the icon-less nav item layout.
    string Diagnostics()
    {
        var sb = new System.Text.StringBuilder();
        string[] keys =
        [
            "ControlCornerRadius", "OverlayCornerRadius", "NavigationViewContentGridCornerRadius",
            "ContentControlThemeFontFamily", "NavigationViewContentBackground", "NavigationViewContentGridBorderBrush",
            "SystemFillColorCritical", "SystemFillColorCriticalBrush", "SystemFillColorCaution", "SystemFillColorSuccess",
            "SystemFillColorAttention", "SystemAccentColor", "AccentFillColorDefaultBrush",
            "InfoBarErrorSeverityBackgroundBrush", "InfoBarWarningSeverityBackgroundBrush",
            "InfoBarSuccessSeverityBackgroundBrush", "InfoBarInformationalSeverityBackgroundBrush",
            "InfoBarErrorSeverityIconBackground", "InfoBarWarningSeverityIconBackground",
            "InfoBarSuccessSeverityIconBackground", "InfoBarInformationalSeverityIconBackground",
            "ListViewItemSelectionIndicatorBrush", "ListViewItemSelectionIndicatorCornerRadius",
            "TitleTextBlockStyle", "SubtitleTextBlockStyle", "BodyTextBlockStyle", "BodyStrongTextBlockStyle", "CaptionTextBlockStyle",
        ];
        var res = Application.Current.Resources;
        foreach (var k in keys)
            sb.AppendLine($"key {k}: {(res.TryGetValue(k, out var v) ? v?.GetType().FullName + " = " + Describe(v) : "NOT FOUND")}");
        var dp = typeof(Microsoft.UI.Xaml.Controls.Primitives.ListViewItemPresenter).GetProperty("SelectionIndicatorVisualEnabledProperty");
        sb.AppendLine($"ListViewItemPresenter.SelectionIndicatorVisualEnabledProperty: {(dp is null ? "NOT FOUND (or trimmed)" : "exists")}");

        var item = (UIElement)Nav.ContainerFromMenuItem(Nav.MenuItems[0]) ?? HomeItem;
        Walk(item, 0);
        return sb.ToString();

        void Walk(DependencyObject d, int depth)
        {
            if (d is FrameworkElement fe && (fe.Name.Length > 0 || fe is TextBlock) && depth < 30)
            {
                var x = fe.TransformToVisual(item).TransformPoint(new Windows.Foundation.Point(0, 0)).X;
                sb.AppendLine($"nav {new string(' ', depth)}{fe.GetType().Name} '{fe.Name}' x={x:F0} w={fe.ActualWidth:F0} vis={fe.Visibility}{(fe is TextBlock t ? " text=" + t.Text : "")}");
            }
            for (var c = 0; c < VisualTreeHelper.GetChildrenCount(d); c++) Walk(VisualTreeHelper.GetChild(d, c), depth + 1);
        }
    }

    static string Describe(object? v) => v switch
    {
        Microsoft.UI.Xaml.Media.SolidColorBrush b => b.Color.ToString(),
        FontFamily f => f.Source,
        Style s => "Style for " + s.TargetType?.Name,
        _ => v?.ToString() ?? "null",
    };

    // Process creation time (kernel) to now.
    static double SinceStart() => (DateTime.Now - Process.GetCurrentProcess().StartTime).TotalMilliseconds;
}
