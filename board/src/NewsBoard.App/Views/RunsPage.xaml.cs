using System.Collections.ObjectModel;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using NewsBoard.Core.Shell;
using Windows.ApplicationModel.DataTransfer;
using WinRT;

namespace NewsBoard.Desktop.Views;

/// <summary>Runs: every run newest first, and one run's steps, AI calls, log and Wrap.</summary>
public sealed partial class RunsPage
{
    // design/board.md "Screen layouts": the sheet is 931, 1271 and 1751 epx at 1100, 1440 and 1920 windows.
    private const double MediumSheet = 1100;
    private const double WideSheet = 1500;

    // Whether a run is open in the stacked layout (below 960 epx), where the detail replaces the list.
    private bool _drilled;

    // Whether the list shows Took and Tokens: only when it fills the sheet (design/board.md V1).
    private bool _figures = true;

    /// <summary>Builds the page; the shell arrives with the navigation. The page is cached, so the list survives screen switches.</summary>
    public RunsPage()
    {
        InitializeComponent();
        ShowTab(LogTab);
        SelectedRule.Follow(RunList);
    }

    /// <summary>The Runs view model, made on first navigation from the shell's Hotline, guard and zone.</summary>
    public RunsViewModel? ViewModel { get; private set; }

    /// <inheritdoc/>
    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        if (ViewModel is null)
        {
            var shell = (ShellViewModel)e.Parameter;
            ViewModel = new RunsViewModel(
                shell.Hotline,
                shell.Guard,
                TimeProvider.System,
                () => shell.Zone,
                new RunRowCollection(),
                new StepRowCollection(),
                new LogRowCollection(),
                new AiCallRowCollection(),
                () => shell.Desk.StalledRuns);
            Bindings.Update();
            await RefreshAsync();
            await ViewModel.OpenFirstAsync();
            Reselect(ViewModel);
            return;
        }

        await RefreshAsync();
    }

    private async Task RefreshAsync()
    {
        if (ViewModel is { } vm)
        {
            await vm.RefreshAsync();
            Reselect(vm);
        }
    }

    // The list is rebuilt on refresh; keep the open run's row selected.
    private void Reselect(RunsViewModel vm) => RunList.SelectedItem = vm.Runs.FirstOrDefault(r => r.Id == vm.OpenRun);

    private async void OnRefresh(object sender, RoutedEventArgs e) => await RefreshAsync();

    private async void OnOlder(object sender, RoutedEventArgs e)
    {
        if (ViewModel is { } vm)
        {
            await vm.LoadOlderAsync();
        }
    }

    private async void OnRunSelected(object sender, SelectionChangedEventArgs e)
    {
        if (ViewModel is { } vm && RunList.SelectedItem is RunRow row && row.Id != vm.OpenRun)
        {
            await vm.OpenAsync(row.Id);
        }
    }

    private void OnRunClick(object sender, ItemClickEventArgs e)
    {
        _drilled = true;
        Layout();
    }

    private void OnBack(object sender, RoutedEventArgs e) => Back();

    private void OnBackKey(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args) => args.Handled = Back();

    private bool Back()
    {
        if (BackButton.Visibility != Visibility.Visible)
        {
            return false;
        }

        _drilled = false;
        Layout();
        RunList.Focus(FocusState.Programmatic);
        return true;
    }

    private async void OnCancel(object sender, RoutedEventArgs e)
    {
        if (ViewModel is not { } vm)
        {
            return;
        }

        // The dialog names and sends the run whose detail is on screen (ShownRun and Heading are set together), never
        // the run just selected, whose detail may not have arrived.
        var run = vm.ShownRun;
        var heading = vm.Heading;
        vm.Guard.Disarm();
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            // Dialogs sit outside Root, in the popup layer: Board's theme, not Windows'.
            RequestedTheme = ActualTheme,
            Style = (Style)Application.Current.Resources["DefaultContentDialogStyle"],
            Title = "Cancel " + heading + "?",
            Content = "A queued or waiting run ends at once. A running run stops its work, then ends cancelled. This cannot be undone.",
            PrimaryButtonText = "Cancel run",
            CloseButtonText = "Keep running",
            DefaultButton = ContentDialogButton.Close,
        };
        if (await dialog.ShowAsync() == ContentDialogResult.Primary)
        {
            await vm.CancelAsync(run);
            Reselect(vm);
        }
    }

    private void OnCopy(object sender, RoutedEventArgs e)
    {
        var package = new DataPackage();
        package.SetText(ViewModel?.FailureReason ?? "");
        Clipboard.SetContent(package);
    }

    private void OnTab(object sender, RoutedEventArgs e) => ShowTab((Button)sender);

    private void ShowTab(Button chosen)
    {
        var underline = new Thickness(0, 0, 0, (double)Application.Current.Resources["NewsBorderSection"]);
        foreach (var (tab, panel) in new (Button, UIElement)[] { (AiTab, AiPanel), (LogTab, LogPanel), (WrapTab, WrapPanel) })
        {
            var on = tab == chosen;
            tab.BorderThickness = on ? underline : default;
            tab.FontFamily = on ? Sans600Swatch.FontFamily : Sans400Swatch.FontFamily;
            AutomationProperties.SetItemStatus(tab, on ? "Chosen" : "");
            panel.Visibility = on ? Visibility.Visible : Visibility.Collapsed;
        }
    }

    private void OnSizeChanged(object sender, SizeChangedEventArgs e) => Layout();

    private void OnRunContainer(ListViewBase sender, ContainerContentChangingEventArgs args)
    {
        if (Cells(args.ItemContainer) is { } row)
        {
            ShowFigures(row);
        }
    }

    // A row's cells: the template is Grid > the selected rule, then the Grid of cells.
    private static Grid? Cells(ContentControl container) =>
        container.ContentTemplateRoot is Grid { Children.Count: 2 } row ? row.Children[1] as Grid : null;

    // Took and Tokens (columns 2 and 3) in the header and every drawn row; rows drawn later follow in OnRunContainer.
    private void ShowFigures(Grid row)
    {
        row.ColumnDefinitions[2].Width = _figures ? new GridLength(104) : new GridLength(0);
        row.ColumnDefinitions[3].Width = _figures ? new GridLength(112) : new GridLength(0);
        foreach (var cell in row.Children.OfType<FrameworkElement>())
        {
            if (Grid.GetColumn(cell) is 2 or 3)
            {
                cell.Visibility = _figures ? Visibility.Visible : Visibility.Collapsed;
            }
        }
    }

    private void Layout()
    {
        if (XamlRoot is null)
        {
            return;
        }

        var resources = Application.Current.Resources;
        var stacked = XamlRoot.Size.Width < (double)resources["NewsBoardStackBelow"];
        var width = ActualWidth;
        var gutter = (double)resources[width < MediumSheet ? "NewsSpace7" : "NewsLayoutGutterDesktop"];
        Sheet.Padding = new Thickness(gutter, gutter, gutter, 0);

        var star = new GridLength(1, GridUnitType.Star);
        ListColumn.Width = stacked
            ? (_drilled ? new GridLength(0) : star)
            : new GridLength(width < MediumSheet ? 464 : width < WideSheet ? 500 : 560);
        if (_figures != stacked)
        {
            _figures = stacked;
            ShowFigures(ListHeader);
            foreach (var item in RunList.ItemsPanelRoot?.Children.OfType<ListViewItem>() ?? [])
            {
                if (Cells(item) is { } row)
                {
                    ShowFigures(row);
                }
            }
        }

        DetailColumn.Width = stacked && !_drilled ? new GridLength(0) : star;
        ListPane.Visibility = stacked && _drilled ? Visibility.Collapsed : Visibility.Visible;
        DetailPane.Visibility = stacked && !_drilled ? Visibility.Collapsed : Visibility.Visible;
        Rule.Visibility = stacked ? Visibility.Collapsed : Visibility.Visible;
        BackButton.Visibility = stacked && _drilled ? Visibility.Visible : Visibility.Collapsed;
        DetailPane.Padding = new Thickness(stacked ? 0 : (double)resources["NewsSpace7"], 0, 0, 0);
    }
}

/// <summary>The runs table's rows, as a type CsWinRT can expose to XAML under Native AOT (board/README.md).</summary>
[GeneratedWinRTExposedType]
public sealed partial class RunRowCollection : ObservableCollection<RunRow>;

/// <summary>The open run's steps, exposed to XAML under Native AOT.</summary>
[GeneratedWinRTExposedType]
public sealed partial class StepRowCollection : ObservableCollection<StepRow>;

/// <summary>The open run's log lines, exposed to XAML under Native AOT.</summary>
[GeneratedWinRTExposedType]
public sealed partial class LogRowCollection : ObservableCollection<LogRow>;

/// <summary>The open run's AI calls, exposed to XAML under Native AOT.</summary>
[GeneratedWinRTExposedType]
public sealed partial class AiCallRowCollection : ObservableCollection<AiCallRow>;
