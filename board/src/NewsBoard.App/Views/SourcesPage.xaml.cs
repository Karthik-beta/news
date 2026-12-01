using System.Collections.ObjectModel;
using System.ComponentModel;
using Microsoft.UI.Xaml.Navigation;
using NewsBoard.Core.Shell;

namespace NewsBoard.Desktop.Views;

/// <summary>The table's rows: a project-defined collection type, which CsWinRT needs for a bound collection under Native AOT.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class SourceRows : ObservableCollection<SourceRow>;

/// <summary>Each source's health, last success, key state, on or off.</summary>
public sealed partial class SourcesPage
{
    /// <summary>Builds the page; the view model arrives with the navigation.</summary>
    public SourcesPage()
    {
        InitializeComponent();
        Sideways.Freeze(TableScroller, PaperSwatch.Fill);
    }

    /// <summary>The Sources view model.</summary>
    public SourcesViewModel ViewModel { get; private set; } = null!;

    /// <summary>What the table shows, copied from the view model's rows.</summary>
    public SourceRows Rows { get; } = new();

    /// <inheritdoc/>
    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        ViewModel = (SourcesViewModel)e.Parameter;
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

    private void OnViewModelChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(SourcesViewModel.Rows))
        {
            Fill();
        }
    }

    private void Fill()
    {
        Rows.Clear();
        foreach (var row in ViewModel.Rows)
        {
            Rows.Add(row);
        }

        Sideways.Place(TableScroller, PaperSwatch.Fill);
    }
}
