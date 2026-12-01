using System.ComponentModel;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using Microsoft.UI.Xaml.Shapes;
using NewsBoard.Core.Desk;
using Windows.ApplicationModel.DataTransfer;
using Windows.Foundation;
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
            case nameof(DeskViewModel.AnswerLine):
                Announce(AnswerText);
                break;
            case nameof(DeskViewModel.DecisionAnswer):
                Announce(DecisionText);
                break;
            case nameof(DeskViewModel.Selected) when ViewModel.Selected is { } row:
                Inbox.ScrollIntoView(row);
                break;
            default:
                break;
        }
    }

    // A live region is announced only when told (WinUI does not watch the text).
    private static void Announce(UIElement element) =>
        FrameworkElementAutomationPeer.CreatePeerForElement(element).RaiseAutomationEvent(AutomationEvents.LiveRegionChanged);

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

    private void OnApprove(object sender, RoutedEventArgs e) => _ = ViewModel.ApproveAsync();

    private void OnRequestChanges(object sender, RoutedEventArgs e) => _ = RequestChangesAsync();

    // Reject cannot be undone, so it asks; the safe button is the default and the ink one (design/board.md R13).
    private async void OnReject(object sender, RoutedEventArgs e)
    {
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Style = (Style)Application.Current.Resources["DefaultContentDialogStyle"],
            Title = ViewModel.RejectQuestion,
            Content = "The run stops at this gate. This cannot be undone.",
            PrimaryButtonText = "Reject",
            CloseButtonText = "Keep waiting",
            DefaultButton = ContentDialogButton.Close,
        };
        if (await dialog.ShowAsync() == ContentDialogResult.Primary)
        {
            await ViewModel.RejectAsync();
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
        Sheet.Padding = new Thickness(gutter, Sheet.Padding.Top, gutter, 0);
        SpendColumn.Width = new GridLength(wide ? 280 : 240);

        var stacked = IsStacked;
        var star = new GridLength(1, GridUnitType.Star);
        var none = new GridLength(0);
        InboxColumn.Width = stacked ? (_detailOpen ? none : star) : new GridLength(Math.Clamp(ActualWidth * 0.28, 320, 400));
        RuleColumn.Width = stacked ? none : GridLength.Auto;
        DetailColumn.Width = stacked && !_detailOpen ? none : star;
        BackButton.Visibility = stacked && _detailOpen ? Visibility.Visible : Visibility.Collapsed;

        // A short window (the 720 x 480 minimum) keeps the inbox in view: the band drops its fine print and the Next
        // line its sentence (its button stays).
        var fine = root.Size.Height < CompactBelowHeight ? Visibility.Collapsed : Visibility.Visible;
        ReserveText.Visibility = fine;
        CostNoteText.Visibility = fine;
        NextText.Visibility = fine;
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
                canvas.Children.Add(Words(hour.Label, x + 3, lanes, CaptionSwatch, Ink3Swatch.Fill));
            }
        }

        // Bars first, then their words on a paper knockout so a label stays readable over a bar.
        var labels = new List<FrameworkElement>();
        foreach (var mark in strip.Marks)
        {
            AddMark(canvas, mark, width, labels);
        }

        foreach (var label in labels)
        {
            canvas.Children.Add(label);
        }

        canvas.Children.Add(Box(now, 0, 2, lanes, InkSwatch.Fill));
        canvas.Children.Add(Words("Now", now + 4, lanes, CaptionSwatch, InkSwatch.Fill));
    }

    private void AddMark(Canvas canvas, StripMark mark, double width, List<FrameworkElement> labels)
    {
        var laneTop = (int)mark.Lane * LaneHeight;
        var top = laneTop + MarkInset;
        var height = LaneHeight - (2 * MarkInset);
        var x = Math.Round(mark.From * width);
        var span = Math.Max(Math.Round((mark.To - mark.From) * width), 2);
        var shapes = new List<FrameworkElement>();
        FrameworkElement? label = null;
        switch (mark.Kind)
        {
            case StripMarkKind.Past:
                shapes.Add(Box(x, top, span, height, ContextSwatch.Fill));
                break;
            case StripMarkKind.Running:
                shapes.Add(Box(x, top, span, height, InkSwatch.Fill));
                label = Knockout(Words(mark.Label, 0, 0, LabelSwatch, InkSwatch.Fill), x + span + 2, laneTop);
                break;
            case StripMarkKind.Failed:
                shapes.Add(Box(x, top, Math.Max(span, 3), height, NeutralSwatch.Fill));
                label = Knockout(Words(mark.Label, 0, 0, StrongSwatch, InkSwatch.Fill), x + Math.Max(span, 3) + 2, laneTop);
                break;
            case StripMarkKind.Scheduled:
                var outline = new Rectangle { Width = 12, Height = height, Stroke = Ink2Swatch.Fill, StrokeThickness = 1, StrokeDashArray = new DoubleCollection { 2, 2 } };
                shapes.Add(Place(outline, x, top));
                break;
            case StripMarkKind.Gate:
                // Crimson's one status job: the gate waiting, a tick when it opened and a dotted line to now.
                var line = new Line { X1 = x, Y1 = laneTop + (LaneHeight / 2), X2 = x + span, Y2 = laneTop + (LaneHeight / 2), Stroke = BrandSwatch.Fill, StrokeThickness = 2, StrokeDashArray = new DoubleCollection { 1, 1.5 } };
                shapes.Add(line);
                shapes.Add(Box(x, laneTop + 2, 2, LaneHeight - 4, BrandSwatch.Fill));
                break;
            case StripMarkKind.Release:
            case StripMarkKind.KeyRelease:
                shapes.Add(Box(x, laneTop + 2, mark.Kind == StripMarkKind.KeyRelease ? 2 : 1, LaneHeight - 4, InkSwatch.Fill));
                break;
            default:
                break;
        }

        if (label is not null)
        {
            shapes.Add(label);
        }

        foreach (var shape in shapes)
        {
            ToolTipService.SetToolTip(shape, mark.Label);
            AutomationProperties.SetName(shape, mark.Label);
            if (mark.RowKey is { } key)
            {
                shape.Tapped += (_, _) => ViewModel.SelectKey(key);
            }

            if (ReferenceEquals(shape, label))
            {
                labels.Add(shape);
            }
            else
            {
                canvas.Children.Add(shape);
            }
        }
    }

    private static Rectangle Box(double x, double y, double width, double height, Brush fill) =>
        Place(new Rectangle { Width = width, Height = height, Fill = fill }, x, y);

    // Style and brush come from the swatches in DeskPage.xaml, read through typed properties: under Native AOT a
    // resource lookup returns an untyped object that cannot be cast to Brush.
    private static TextBlock Words(string text, double x, double y, TextBlock look, Brush brush) =>
        Place(new TextBlock { Text = text, Style = look.Style, Foreground = brush, TextWrapping = TextWrapping.NoWrap }, x, y);

    private Border Knockout(TextBlock words, double x, double y) =>
        Place(new Border { Background = PaperSwatch.Fill, Padding = new Thickness(2, 0, 2, 0), Height = LaneHeight, Child = words }, x, y);

    private static T Place<T>(T element, double x, double y)
        where T : UIElement
    {
        Canvas.SetLeft(element, x);
        Canvas.SetTop(element, y);
        return element;
    }
}
