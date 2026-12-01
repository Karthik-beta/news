using System.Collections.ObjectModel;
using System.ComponentModel;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Navigation;
using NewsBoard.Core.Shell;

namespace NewsBoard.Desktop.Views;

/// <summary>The chart's bars: a project-defined collection type, which CsWinRT needs for a bound collection under Native AOT.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class UsageBars : ObservableCollection<UsageBar>;

/// <summary>The By preset table's rows, likewise.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class UsagePresetRows : ObservableCollection<UsageRow>;

/// <summary>The By model table's rows, likewise.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class UsageModelRows : ObservableCollection<UsageRow>;

/// <summary>The By step table's rows, likewise.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class UsageStepRows : ObservableCollection<UsageRow>;

/// <summary>The last 7 days of tokens against the cap, and the By preset, By model and By step tables.</summary>
public sealed partial class UsagePage
{
    // The template's day column (96), value column (104) and the plot's right margin (8).
    private const double PlotSideColumns = 96 + 104 + 8;

    /// <summary>Builds the page; the view model arrives with the navigation.</summary>
    public UsagePage() => InitializeComponent();

    /// <summary>The Usage view model.</summary>
    public UsageViewModel ViewModel { get; private set; } = null!;

    /// <summary>The chart's bars, copied from the view model.</summary>
    public UsageBars Bars { get; } = new();

    /// <summary>The By preset rows, copied from the view model.</summary>
    public UsagePresetRows Presets { get; } = new();

    /// <summary>The By model rows, copied from the view model.</summary>
    public UsageModelRows Models { get; } = new();

    /// <summary>The By step rows, copied from the view model.</summary>
    public UsageStepRows Steps { get; } = new();

    /// <inheritdoc/>
    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        ViewModel = (UsageViewModel)e.Parameter;
        ViewModel.PropertyChanged += OnViewModelChanged;
        Fill();
        Bindings.Update();
        base.OnNavigatedTo(e);
        _ = ViewModel.LoadAsync();
    }

    /// <inheritdoc/>
    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        ViewModel.PropertyChanged -= OnViewModelChanged;
        base.OnNavigatedFrom(e);
    }

    private void OnPlotSizeChanged(object sender, SizeChangedEventArgs e) =>
        ViewModel.SetPlotWidth(e.NewSize.Width - PlotSideColumns);

    private void OnViewModelChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(UsageViewModel.Bars) or nameof(UsageViewModel.Presets) or nameof(UsageViewModel.Models) or nameof(UsageViewModel.Steps))
        {
            Fill();
        }
    }

    private void Fill()
    {
        Bars.Clear();
        foreach (var bar in ViewModel.Bars)
        {
            Bars.Add(bar);
        }

        Presets.Clear();
        foreach (var row in ViewModel.Presets)
        {
            Presets.Add(row);
        }

        Models.Clear();
        foreach (var row in ViewModel.Models)
        {
            Models.Add(row);
        }

        Steps.Clear();
        foreach (var row in ViewModel.Steps)
        {
            Steps.Add(row);
        }
    }
}
