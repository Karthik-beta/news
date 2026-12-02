using System.Collections.ObjectModel;
using System.ComponentModel;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;
using NewsBoard.Core.Shell;

namespace NewsBoard.Desktop.Views;

/// <summary>The preset list: a project-defined collection type, which CsWinRT needs for a bound collection under Native AOT.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class PresetRows : ObservableCollection<PresetRow>;

/// <summary>The start form's fields, likewise.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class ArgFields : ObservableCollection<ArgField>;

/// <summary>An open form's questions, likewise.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class FormQuestions : ObservableCollection<FormQuestion>;

/// <summary>Each preset, what it does, its due and heavy markers, and its form.</summary>
public sealed partial class StartRunPage
{
    // design/board.md "Screen layouts": the sheet is 931, 1271 and 1751 epx at 1100, 1440 and 1920 windows.
    private const double MediumSheet = 1100;
    private const double WideSheet = 1500;

    // design/board.md D8: below this window height, fine print folds away rather than squeezing the list.
    private const double ShortWindow = 640;

    // Whether a preset's form is open in the stacked layout (below 960 epx), where it replaces the list.
    private bool _drilled;

    // Whether the window is short enough that descriptions fold to one line.
    private bool _short;

    // The preset whose form the form pane shows, so the pane scrolls to its top only when that changes.
    private string? _formFor;

    /// <summary>Builds the page; the view model arrives with the navigation.</summary>
    public StartRunPage() => InitializeComponent();

    /// <summary>The Start a run view model.</summary>
    public StartRunViewModel ViewModel { get; private set; } = null!;

    /// <summary>The presets, copied from the view model.</summary>
    public PresetRows Rows { get; } = new();

    /// <summary>The selected preset's fields.</summary>
    public ArgFields Fields { get; } = new();

    /// <summary>The open form's questions.</summary>
    public FormQuestions Questions { get; } = new();

    /// <inheritdoc/>
    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        // The page is cached and the view model lives as long as the shell: wire and fill once, as the Desk does. A warm
        // switch that refilled the lists and re-ran every binding cost most of the 100 ms budget (design/board.md W8).
        if (ViewModel is null)
        {
            ViewModel = (StartRunViewModel)e.Parameter;
            ViewModel.PropertyChanged += OnViewModelChanged;
            FillRows();
            FillSelected();
            FillQuestions();
            Bindings.Update();
        }

        base.OnNavigatedTo(e);
        _ = ViewModel.LoadAsync();
    }

    private void OnPresetSelected(object sender, SelectionChangedEventArgs e)
    {
        if (PresetList.SelectedItem is PresetRow row)
        {
            ViewModel.Select(row);
        }
    }

    // A click (or Enter) on a preset opens its form; in the stacked layout that drills in.
    private void OnPresetClick(object sender, ItemClickEventArgs e) => OpenForm();

    // In the stacked layout the form replaces the list.
    internal void OpenForm()
    {
        _drilled = true;
        Layout();
    }

#if FIXTURE
    // The screenshot harness, once the layout has settled: the chosen preset in view in the list, and the waiting
    // run's form (its questions) in view. The form pane scrolls only when the questions start below the window, so the
    // preset's heading and description stay in view wherever they fit with them.
    internal void ScrollToChosen(FrameworkElement root)
    {
        if (PresetList.SelectedItem is { } row && PresetList.Visibility == Visibility.Visible)
        {
            PresetList.ScrollIntoView(row);
        }

        if (!FormInView(root))
        {
            FormSection.StartBringIntoView(new BringIntoViewOptions { VerticalAlignmentRatio = 0, AnimationDesired = false });
        }
    }

    // Whether the form's section is shown and starts inside the window.
    internal bool FormInView(FrameworkElement root)
    {
        if (FormPane.Visibility != Visibility.Visible || FormSection.Visibility != Visibility.Visible || FormSection.ActualHeight <= 0)
        {
            return false;
        }

        var top = FormSection.TransformToVisual(root).TransformPoint(new Windows.Foundation.Point(0, 0)).Y;
        return top >= 0 && top < root.ActualHeight;
    }
#endif

    private void OnBack(object sender, RoutedEventArgs e) => Back();

    // Esc first leaves a text field (the keyboard map); only then does it go back.
    private void OnBackKey(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args) =>
        args.Handled = FocusManager.GetFocusedElement(XamlRoot) is not TextBox && Back();

    private bool Back()
    {
        if (BackButton.Visibility != Visibility.Visible)
        {
            return false;
        }

        _drilled = false;
        Layout();
        PresetList.Focus(FocusState.Programmatic);
        return true;
    }

    private void OnSizeChanged(object sender, SizeChangedEventArgs e) => Layout();

    private void OnPresetContainer(ListViewBase sender, ContainerContentChangingEventArgs args) => Fold(args.ItemContainer);

    // Below 640 epx of height a preset's description folds to one line (D8, V10), so three presets stay in view; the
    // form shows it whole. The template is Grid > StackPanel > Name, Markers, Description.
    private void Fold(ContentControl container)
    {
        if (container.ContentTemplateRoot is Grid grid && grid.Children.Count > 1 && grid.Children[1] is StackPanel panel
            && panel.Children.Count > 2 && panel.Children[2] is TextBlock description)
        {
            description.MaxLines = _short ? 1 : 0;
            description.TextTrimming = _short ? TextTrimming.CharacterEllipsis : TextTrimming.None;
        }
    }

    // design/board.md "Screen layouts": presets 320, 360 and 400 beside the form at 1100, 1440 and 1920; below 960 epx
    // the presets fill the sheet and the form replaces them once one is opened.
    private void Layout()
    {
        if (XamlRoot is null)
        {
            return;
        }

        var stacked = XamlRoot.Size.Width < (double)Application.Current.Resources["NewsBoardStackBelow"];
        var star = new GridLength(1, GridUnitType.Star);
        var width = ActualWidth;
        ListColumn.Width = stacked
            ? (_drilled ? new GridLength(0) : star)
            : new GridLength(width < MediumSheet ? 320 : width < WideSheet ? 360 : 400);
        FormColumn.Width = stacked && !_drilled ? new GridLength(0) : star;
        PresetList.Visibility = stacked && _drilled ? Visibility.Collapsed : Visibility.Visible;
        PresetList.BorderThickness = stacked ? default : new Thickness(0, 0, (double)Application.Current.Resources["NewsBorderHairline"], 0);
        FormPane.Visibility = stacked && !_drilled ? Visibility.Collapsed : Visibility.Visible;
        FormPane.Padding = new Thickness(stacked ? 0 : (double)Application.Current.Resources["NewsSpace7"], 0, 0, 0);
        BackButton.Visibility = stacked && _drilled ? Visibility.Visible : Visibility.Collapsed;

        var fold = XamlRoot.Size.Height < ShortWindow;
        if (fold != _short)
        {
            _short = fold;
            foreach (var item in PresetList.ItemsPanelRoot?.Children.OfType<ListViewItem>() ?? [])
            {
                Fold(item);
            }
        }
    }

    private void OnStart(object sender, RoutedEventArgs e) => _ = ViewModel.StartAsync();

    private void OnQueue(object sender, RoutedEventArgs e) => _ = ViewModel.QueueAsync();

    private void OnSendForm(object sender, RoutedEventArgs e) => _ = ViewModel.SendFormAsync();

    private void OnViewModelChanged(object? sender, PropertyChangedEventArgs e)
    {
        switch (e.PropertyName)
        {
            case nameof(StartRunViewModel.Rows):
                FillRows();
                break;
            case nameof(StartRunViewModel.Selected):
                FillSelected();
                break;
            case nameof(StartRunViewModel.FormQuestions):
                FillQuestions();
                break;
            default:
                break;
        }
    }

    private void FillRows()
    {
        Rows.Clear();
        foreach (var row in ViewModel.Rows)
        {
            Rows.Add(row);
        }
    }

    private void FillSelected()
    {
        Fields.Clear();
        if (ViewModel.Selected is { } selected)
        {
            foreach (var field in selected.Fields)
            {
                Fields.Add(field);
            }

            // Another preset's form opens at its top (heading and description in view), not at the last one's offset;
            // a reload that brings back the same preset keeps the scroll.
            if (selected.Id != _formFor)
            {
                _formFor = selected.Id;
                FormScroller.ChangeView(null, 0, null, disableAnimation: true);
            }
        }

        if (!ReferenceEquals(PresetList.SelectedItem, ViewModel.Selected))
        {
            PresetList.SelectedItem = ViewModel.Selected;
        }
    }

    private void FillQuestions()
    {
        Questions.Clear();
        foreach (var question in ViewModel.FormQuestions)
        {
            Questions.Add(question);
        }
    }
}
