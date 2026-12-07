using System.ComponentModel;
using System.Runtime.InteropServices;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Xaml.Navigation;
using Microsoft.UI.Xaml.Shapes;
using NewsBoard.Core.Desk;
using Windows.ApplicationModel.DataTransfer;
using Windows.Foundation;
using Windows.Storage.Streams;
using Windows.System;
using Windows.UI.Core;

namespace NewsBoard.Desktop.Views;

/// <summary>
/// The Desk, the default screen. The view model finishes every string; this file only lays out by width, draws the
/// time strip from the view model's fractions, routes the Desk keys and asks before Reject.
/// </summary>
public sealed partial class DeskPage
{
    // The strip's lane and hour-row heights, as in DeskPage.xaml's RowDefinitions.
    private const double LaneHeight = 22;
    private const double MarkInset = 5;

    // design/board.md, "Screen layouts": the strip uses 6-hour labels under this width.
    private const double SixHourLabelsBelow = 700;

    // design/board.md W9: below this window height the Desk drops its fine print (ApplyWidth).
    private const double CompactBelowHeight = 640;

    // An hour label this close to the Now line is left out, so "Now" stays readable.
    private const double NowLabelRoom = 36;

    // design/board.md, "Screen layouts": the 1440 epx column, where the gutter and the spend column widen.
    private const double WideWindow = 1440;

    private bool _wired;
    private bool _detailOpen;

    // The decoded screenshots of the gate shown, by theme and size, and which pick is the latest (a decode may be overtaken).
    private readonly Dictionary<string, BitmapImage> _pictures = new(StringComparer.Ordinal);
    private int _pick;

    /// <summary>Builds the page; the view model arrives with the navigation.</summary>
    public DeskPage() => InitializeComponent();

    /// <summary>The Desk's view model (the shell's, passed as the navigation parameter).</summary>
    public DeskViewModel ViewModel { get; private set; } = null!;

    /// <inheritdoc/>
    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        ViewModel = (DeskViewModel)e.Parameter;
        if (!_wired)
        {
            // The page is cached (NavigationCacheMode Required), so this runs once: switching back costs no rebuild.
            _wired = true;
            ViewModel.PropertyChanged += OnViewModelChanged;
            ActualThemeChanged += (_, _) => DrawStrip();
            Loaded += (_, _) => Inbox.Focus(FocusState.Programmatic);
            Bindings.Update();

            // The screenshot shown first: this window's theme, at desktop width.
            PreviewThemeBar.SelectedItem = PreviewThemeBar.Items[ActualTheme == ElementTheme.Dark ? 1 : 0];
            PreviewSizeBar.SelectedItem = PreviewSizeBar.Items[0];
        }

        base.OnNavigatedTo(e);
        ApplyWidth();
        DrawStrip();
    }

    private bool IsStacked => XamlRoot is { } root && root.Size.Width < (double)Application.Current.Resources["NewsBoardStackBelow"];

    private void OnViewModelChanged(object? sender, PropertyChangedEventArgs e)
    {
        switch (e.PropertyName)
        {
            case nameof(DeskViewModel.Strip):
                DrawStrip();
                break;
            case nameof(DeskViewModel.IsLoaded):
                ApplyWidth();
                break;
            case nameof(DeskViewModel.AnswerLine):
                Announce(AnswerText);
                break;
            case nameof(DeskViewModel.DecisionAnswer):
                Announce(DecisionText);
                break;
            case nameof(DeskViewModel.PreviewShots):
                _pictures.Clear();
                _ = ShowPreviewAsync();
                break;
            case nameof(DeskViewModel.PreviewMessage) when ViewModel.PreviewMessage.Length > 0:
                Announce(PreviewText);
                break;
            case nameof(DeskViewModel.Selected) when ViewModel.Selected is { } row:
                Inbox.ScrollIntoView(row);
                break;
            default:
                break;
        }
    }

    // A live region is announced only when told (WinUI does not watch the text). A section not on screen yet has no peer.
#pragma warning disable CA1508 // The annotation says never null; WinUI answers null for an element that is not on screen yet.
    private static void Announce(UIElement element) =>
        FrameworkElementAutomationPeer.CreatePeerForElement(element)?.RaiseAutomationEvent(AutomationEvents.LiveRegionChanged);
#pragma warning restore CA1508

    // Single keys act only outside text fields and without Ctrl or Alt (design/board.md, "Keyboard map").
    private void OnDeskKeyDown(object sender, KeyRoutedEventArgs e)
    {
        var focused = FocusManager.GetFocusedElement(XamlRoot);
        if (focused is TextBox or PasswordBox or RichEditBox or AutoSuggestBox || IsDown(VirtualKey.Control) || IsDown(VirtualKey.Menu))
        {
            return;
        }

        switch (e.Key)
        {
            case VirtualKey.J:
                ViewModel.SelectNext();
                break;
            case VirtualKey.K:
                ViewModel.SelectPrevious();
                break;
            case VirtualKey.A:
                _ = ViewModel.ApproveAsync();
                break;
            case VirtualKey.C:
                _ = RequestChangesAsync();
                break;
            case VirtualKey.Enter when IsStacked && focused is ListViewItem && ViewModel.HasDetail:
                OpenDetail(true);
                break;
            case VirtualKey.Escape when _detailOpen:
            case VirtualKey.GoBack when _detailOpen:
                OpenDetail(false);
                break;
            default:
                return;
        }

        e.Handled = true;
    }

    private static bool IsDown(VirtualKey key) =>
        (InputKeyboardSource.GetKeyStateForCurrentThread(key) & CoreVirtualKeyStates.Down) == CoreVirtualKeyStates.Down;

    private async Task RequestChangesAsync()
    {
        if (!await ViewModel.RequestChangesAsync() && ViewModel.IsGateDetail && string.IsNullOrWhiteSpace(ViewModel.Note))
        {
            NoteBox.Focus(FocusState.Keyboard);
        }
    }

    // Light or Dark, Desktop or Phone: one of the four screenshots at a time, the chosen word marked (design/board.md).
    private void OnPreviewChoice(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        Choices.Mark(sender, Sans400Swatch.FontFamily, Sans600Swatch.FontFamily);
        _ = ShowPreviewAsync();
    }

    private async Task ShowPreviewAsync()
    {
        var pick = ++_pick;
        if (!ViewModel.PreviewReady
            || PreviewThemeBar.SelectedItem?.Tag is not string theme
            || PreviewSizeBar.SelectedItem?.Tag is not string size
            || ViewModel.PreviewShots.FirstOrDefault(s => s.View.Theme == theme && s.View.Size == size) is not { } shot)
        {
            PreviewImage.Source = null;
            PreviewCaption.Text = "";
            return;
        }

        try
        {
            var key = theme + "/" + size;
            if (!_pictures.TryGetValue(key, out var picture))
            {
                picture = await DecodeAsync(shot.Png);
                _pictures[key] = picture;
            }

            if (pick == _pick)
            {
                PreviewImage.Source = picture;
                PreviewCaption.Text = shot.Label;
                AutomationProperties.SetName(PreviewImage, "The home page with this draft: " + shot.Label);
            }
        }
        catch (Exception e) when (e is COMException or ArgumentException or InvalidOperationException)
        {
            PreviewImage.Source = null;
            PreviewCaption.Text = "Board could not show this screenshot: " + e.Message;
        }
    }

    private static async Task<BitmapImage> DecodeAsync(ReadOnlyMemory<byte> png)
    {
        using var stream = new InMemoryRandomAccessStream();
        using (var writer = new DataWriter(stream))
        {
            writer.WriteBytes(png.ToArray());
            await writer.StoreAsync();
            writer.DetachStream();
        }

        stream.Seek(0);
        var image = new BitmapImage();
        await image.SetSourceAsync(stream);
        return image;
    }

    private void OnTryPreviewAgain(object sender, RoutedEventArgs e) => ViewModel.TryPreviewAgain();

    private void OnApprove(object sender, RoutedEventArgs e) => _ = ViewModel.ApproveAsync();

    private void OnRequestChanges(object sender, RoutedEventArgs e) => _ = RequestChangesAsync();

    // Reject cannot be undone, so it asks; the safe button is the default and the ink one (design/board.md R13).
    // The dialog names one gate; the view model sends only if that gate, with the same subject, is still the one shown.
    private async void OnReject(object sender, RoutedEventArgs e)
    {
        if (ViewModel.Target is not { } asked)
        {
            return;
        }

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            // Dialogs sit outside Root, in the popup layer: Board's theme, not Windows'.
            RequestedTheme = ActualTheme,
            Style = (Style)Application.Current.Resources["DefaultContentDialogStyle"],
            Title = ViewModel.RejectQuestion,
            Content = "The run stops at this gate. This cannot be undone.",
            PrimaryButtonText = "Reject",
            CloseButtonText = "Keep waiting",
            DefaultButton = ContentDialogButton.Close,
        };
        if (await dialog.ShowAsync() == ContentDialogResult.Primary)
        {
            await ViewModel.RejectAsync(asked);
        }
    }

    private void OnOpenNext(object sender, RoutedEventArgs e) => ViewModel.OpenNext();

    private void OnStartRun(object sender, RoutedEventArgs e) => ViewModel.OpenStartRun();

    private void OnOpenCredentials(object sender, RoutedEventArgs e) => ViewModel.OpenCredentials();

    private void OnCopyReason(object sender, RoutedEventArgs e) => Copy(ViewModel.DetailReason);

    private void OnCopyDecision(object sender, RoutedEventArgs e) => Copy(ViewModel.DecisionAnswer);

    private void OnCopyAnswer(object sender, RoutedEventArgs e) => Copy(ViewModel.AnswerLine);

    private void OnBack(object sender, RoutedEventArgs e) => OpenDetail(false);

    private static void Copy(string text)
    {
        var package = new DataPackage();
        package.SetText(text);
        Clipboard.SetContent(package);
    }

    private void OnInboxSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        // Removals are ignored: a refresh replacing the selected row's instance must not clear the selection.
        if (e.AddedItems.Count > 0 && e.AddedItems[0] is InboxRow row)
        {
            ViewModel.SelectRow(row);
        }
    }

    private void OnInboxItemClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is InboxRow { IsItem: true } row)
        {
            ViewModel.SelectRow(row);
            if (IsStacked)
            {
                OpenDetail(true);
            }
        }
    }

    // Headings are disabled containers: they take no focus and no selection, and J, K and the arrows pass over them.
    [System.Diagnostics.CodeAnalysis.SuppressMessage("Performance", "CA1822:Mark members as static", Justification = "XAML wires event handlers to instance methods.")]
    private void OnInboxContainerChanging(ListViewBase sender, ContainerContentChangingEventArgs args)
    {
        if (args.Item is InboxRow row)
        {
            args.ItemContainer.IsEnabled = row.IsItem;
        }
    }

    private void OnSizeChanged(object sender, SizeChangedEventArgs e) => ApplyWidth();

    private void OnStripSizeChanged(object sender, SizeChangedEventArgs e) => DrawStrip();

    private void OpenDetail(bool open)
    {
        _detailOpen = open;
        ApplyWidth();
        if (!open)
        {
            Inbox.Focus(FocusState.Keyboard);
        }
    }

    // design/board.md, "Screen layouts": gutters 24 then 32 from a 1440 epx window, spend 240 then 280, the inbox 28%
    // of the sheet clamped to 320–400; below 960 epx the inbox and the detail stack and the detail drills in.
    private void ApplyWidth()
    {
        if (XamlRoot is not { } root)
        {
            return;
        }

        var resources = Application.Current.Resources;
        var wide = root.Size.Width >= WideWindow;
        var gutter = (double)resources[wide ? "NewsLayoutGutterDesktop" : "NewsSpace7"];
        SpendColumn.Width = new GridLength(wide ? 280 : 240);

        var stacked = IsStacked;
        var star = new GridLength(1, GridUnitType.Star);
        var none = new GridLength(0);
        InboxColumn.Width = stacked ? (_detailOpen ? none : star) : new GridLength(Math.Clamp(ActualWidth * 0.28, 320, 400));
        RuleColumn.Width = stacked ? none : GridLength.Auto;
        DetailColumn.Width = stacked && !_detailOpen ? none : star;
        BackButton.Visibility = stacked && _detailOpen ? Visibility.Visible : Visibility.Collapsed;

        // A short window (the 720 x 480 minimum) keeps three inbox rows and the actions in view: the band folds into one
        // spend line (the strip goes; the inbox carries its runs) and the Next line keeps only its buttons.
        var compact = root.Size.Height < CompactBelowHeight;
        var full = compact ? Visibility.Collapsed : Visibility.Visible;

        // Until a status board has been read (the service is down) there is no strip or spend to show: the band goes
        // rather than leave an empty strip and a blank gap; the banner and the inbox note say why.
        var loaded = ViewModel?.IsLoaded == true;
        Band.Visibility = loaded && !compact ? Visibility.Visible : Visibility.Collapsed;
        CompactBand.Visibility = loaded && compact ? Visibility.Visible : Visibility.Collapsed;
        NextCaption.Visibility = full;
        NextText.Visibility = full;
        Sheet.Padding = new Thickness(gutter, compact ? 12 : 20, gutter, 0);
        if (!stacked)
        {
            _detailOpen = false;
        }
    }

    private void DrawStrip()
    {
        var canvas = StripCanvas;
        canvas.Children.Clear();
        var width = canvas.ActualWidth;
        if (!_wired || width <= 0)
        {
            return;
        }

        canvas.Clip = new RectangleGeometry { Rect = new Rect(0, 0, width, canvas.ActualHeight) };
        var strip = ViewModel.Strip;
        var lanes = 3 * LaneHeight;
        var now = Math.Round(strip.Now * width);
        foreach (var hour in strip.Hours)
        {
            if (width < SixHourLabelsBelow && !hour.EverySix)
            {
                continue;
            }

            var x = Math.Round(hour.At * width);
            canvas.Children.Add(Box(x, 0, 1, lanes, RuleSwatch.Fill));
            if (x > now + NowLabelRoom || x + NowLabelRoom < now)
            {
                // An hour label that would run past the strip's right edge is left out, never cut ("21:0").
                var label = Words(hour.Label, x + 3, lanes, CaptionSwatch, Ink3Swatch.Fill);
                label.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
                if (x + 3 + label.DesiredSize.Width <= width)
                {
                    canvas.Children.Add(label);
                }
            }
        }

        var spans = new List<MarkSpan>();
        foreach (var mark in strip.Marks)
        {
            var from = Math.Round(mark.From * width);
            spans.Add(new MarkSpan(mark, from, from + Math.Max(Math.Round((mark.To - mark.From) * width), 2)));
        }

        foreach (var span in spans)
        {
            AddMark(canvas, span);
        }

        // Failed runs' labels go first (D8): they say what needs a look, so they get the free space before the rest.
        var placed = new List<MarkSpan>();
        foreach (var span in spans.OrderBy(s => s.Mark.Kind != StripMarkKind.Failed))
        {
            AddLabel(canvas, span, spans, placed, now, width);
        }

        canvas.Children.Add(Box(now, 0, 2, lanes, InkSwatch.Fill));
        canvas.Children.Add(Words("Now", now + 4, lanes, CaptionSwatch, InkSwatch.Fill));
    }

    private void AddMark(Canvas canvas, MarkSpan span)
    {
        var (mark, x, end) = span;
        var laneTop = (int)mark.Lane * LaneHeight;
        var top = laneTop + MarkInset;
        var height = LaneHeight - (2 * MarkInset);
        var middle = laneTop + (LaneHeight / 2);
        FrameworkElement[] shapes = mark.Kind switch
        {
            StripMarkKind.Past => [Box(x, top, end - x, height, ContextSwatch.Fill)],
            StripMarkKind.Running => [Box(x, top, end - x, height, InkSwatch.Fill)],
            StripMarkKind.Failed => [Box(x, top, Math.Max(end - x, 3), height, NeutralSwatch.Fill)],
            StripMarkKind.Scheduled =>
            [
                Place(new Rectangle { Width = 12, Height = height, Stroke = Ink2Swatch.Fill, StrokeThickness = 1, StrokeDashArray = new DoubleCollection { 2, 2 } }, x, top),
            ],

            // Crimson's one status job: the gate waiting, a tick when it opened and a dotted line to now.
            StripMarkKind.Gate =>
            [
                new Line { X1 = x, Y1 = middle, X2 = end, Y2 = middle, Stroke = BrandSwatch.Fill, StrokeThickness = 2, StrokeDashArray = new DoubleCollection { 1, 1.5 } },
                Box(x, laneTop + 2, 2, LaneHeight - 4, BrandSwatch.Fill),
            ],
            StripMarkKind.KeyRelease => [Box(x, laneTop + 2, 2, LaneHeight - 4, InkSwatch.Fill)],
            StripMarkKind.Release => [Box(x, laneTop + 2, 1, LaneHeight - 4, InkSwatch.Fill)],
            _ => [],
        };
        foreach (var shape in shapes)
        {
            Describe(shape, mark);
            canvas.Children.Add(shape);
        }
    }

    // Running and failed runs carry words. A label goes only where it fits whole: inside a running bar (paper on ink,
    // ending before Now), else beside its mark in free space in the lane, on the mark's side of Now and inside the
    // strip. A label that fits nowhere is left out: the inbox says it in full. Labels never cover a mark or another
    // label: each label drawn joins placed, which the search treats as taken, like the marks.
    private void AddLabel(Canvas canvas, MarkSpan span, List<MarkSpan> spans, List<MarkSpan> placed, double now, double width)
    {
        var (mark, from, to) = span;
        if (mark.Kind is not (StripMarkKind.Running or StripMarkKind.Failed))
        {
            return;
        }

        var words = Words(mark.Label, 0, 0, mark.Kind == StripMarkKind.Failed ? StrongSwatch : LabelSwatch, InkSwatch.Fill);
        words.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        var size = words.DesiredSize;
        double? at = null;
        if (mark.Kind == StripMarkKind.Running && Math.Min(to, now) - from >= size.Width + 8)
        {
            at = Math.Min(to, now) - size.Width - 4;
            words.Foreground = PaperSwatch.Fill;
        }
        else
        {
            var left = 0.0;
            var right = width;
            foreach (var other in spans.Concat(placed))
            {
                if (ReferenceEquals(other, span) || other.Mark.Lane != mark.Lane)
                {
                    continue;
                }

                if (other.To <= from)
                {
                    left = Math.Max(left, other.To);
                }
                else if (other.From >= to)
                {
                    right = Math.Min(right, other.From);
                }
            }

            if (to <= now)
            {
                right = Math.Min(right, now);
            }
            else
            {
                left = Math.Max(left, now + 2);
            }

            if (to + 4 + size.Width + 2 <= right)
            {
                at = to + 4;
            }
            else if (from - 4 - size.Width - 2 >= left)
            {
                at = from - 4 - size.Width;
            }
        }

        if (at is { } x)
        {
            placed.Add(new MarkSpan(mark, x, x + size.Width));
            Describe(words, mark);
            canvas.Children.Add(Place(words, x, ((int)mark.Lane * LaneHeight) + ((LaneHeight - size.Height) / 2)));
        }
    }

    private void Describe(FrameworkElement element, StripMark mark)
    {
        ToolTipService.SetToolTip(element, mark.Label);
        AutomationProperties.SetName(element, mark.Label);
        if (mark.RowKey is { } key)
        {
            element.Tapped += (_, _) => ViewModel.SelectKey(key);
        }
    }

    private static Rectangle Box(double x, double y, double width, double height, Brush fill) =>
        Place(new Rectangle { Width = width, Height = height, Fill = fill }, x, y);

    // Style and brush come from the swatches in DeskPage.xaml, read through typed properties: under Native AOT a
    // resource lookup returns an untyped object that cannot be cast to Brush.
    private static TextBlock Words(string text, double x, double y, TextBlock look, Brush brush) =>
        Place(new TextBlock { Text = text, Style = look.Style, Foreground = brush, TextWrapping = TextWrapping.NoWrap }, x, y);

    private static T Place<T>(T element, double x, double y)
        where T : UIElement
    {
        Canvas.SetLeft(element, x);
        Canvas.SetTop(element, y);
        return element;
    }

    /// <summary>How many inbox rows are wholly in view (the screenshot harness checks the minimum window shows three).</summary>
    internal int RowsInView()
    {
        if (Inbox.Visibility != Visibility.Visible || Inbox.ItemsPanelRoot is not { } panel || Inbox.ActualHeight <= 0)
        {
            return 0;
        }

        var count = 0;
        foreach (var child in panel.Children)
        {
            if (child is ListViewItem { Visibility: Visibility.Visible } item && item.ActualHeight > 0)
            {
                var box = item.TransformToVisual(Inbox).TransformBounds(new Rect(0, 0, item.ActualWidth, item.ActualHeight));
                if (box.Top >= -0.5 && box.Bottom <= Inbox.ActualHeight + 0.5)
                {
                    count++;
                }
            }
        }

        return count;
    }

    /// <summary>The Approve button is wholly inside the window (the harness checks it on a gate with screenshots at 1280 x 800).</summary>
    internal bool ApproveInView(FrameworkElement root)
    {
        if (ApproveButton.Visibility != Visibility.Visible || ApproveButton.ActualHeight <= 0)
        {
            return false;
        }

        var box = ApproveButton.TransformToVisual(root).TransformBounds(new Rect(0, 0, ApproveButton.ActualWidth, ApproveButton.ActualHeight));
        return box.Top >= -0.5 && box.Bottom <= root.ActualHeight + 0.5;
    }

    /// <summary>
    /// Why the time strip's words look wrong, or null: two text labels that overlap, or one that runs past the strip's
    /// right edge. The self-test and the screenshot harness check it (design/board.md D8).
    /// </summary>
    internal string? StripProblem()
    {
        var width = StripCanvas.ActualWidth;
        var labels = StripCanvas.Children.OfType<TextBlock>()
            .Select(t => (t.Text, Box: new Rect(Canvas.GetLeft(t), Canvas.GetTop(t), t.ActualWidth, t.ActualHeight)))
            .ToList();
        for (var i = 0; i < labels.Count; i++)
        {
            if (labels[i].Box.Right > width + 0.5)
            {
                return "strip label \"" + labels[i].Text + "\" runs past the strip's right edge";
            }

            for (var j = i + 1; j < labels.Count; j++)
            {
                var (a, b) = (labels[i].Box, labels[j].Box);
                if (a.Left < b.Right && b.Left < a.Right && a.Top < b.Bottom && b.Top < a.Bottom)
                {
                    return "strip labels \"" + labels[i].Text + "\" and \"" + labels[j].Text + "\" overlap";
                }
            }
        }

        return null;
    }

    private sealed record MarkSpan(StripMark Mark, double From, double To);
}
