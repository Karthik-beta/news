using System.Collections.ObjectModel;
using System.ComponentModel;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;
using NewsBoard.Core.Shell;

namespace NewsBoard.Desktop.Views;

/// <summary>The table's rows: a project-defined collection type, which CsWinRT needs for a bound collection under Native AOT.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class HomeVersionRows : ObservableCollection<HomeVersionRow>;

/// <summary>Curations of the home page, which one is live, and roll back.</summary>
public sealed partial class HomeVersionsPage
{
    /// <summary>Builds the page; the view model arrives with the navigation.</summary>
    public HomeVersionsPage() => InitializeComponent();

    /// <summary>The Home versions view model.</summary>
    public HomeVersionsViewModel ViewModel { get; private set; } = null!;

    /// <summary>What the table shows, copied from the view model's rows.</summary>
    public HomeVersionRows Rows { get; } = new();

    /// <inheritdoc/>
    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        ViewModel = (HomeVersionsViewModel)e.Parameter;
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

    // The row comes from the clicked button's Tag, the same object the dialog's words and the request read.
    private void OnRollbackClick(object sender, RoutedEventArgs e) => _ = ConfirmAndRollBackAsync((HomeVersionRow)((FrameworkElement)sender).Tag);

    private async Task ConfirmAndRollBackAsync(HomeVersionRow row)
    {
        ViewModel.Guard.Disarm();
        // design/board.md: the safe button is the default; no red, the words carry it.
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            // Dialogs sit outside Root, in the popup layer: Board's theme, not Windows'.
            RequestedTheme = ActualTheme,
            Style = (Style)Application.Current.Resources["DefaultContentDialogStyle"],
            Title = row.ConfirmTitle,
            Content = row.ConfirmBody,
            PrimaryButtonText = row.ActionName,
            CloseButtonText = "Keep the live page",
            DefaultButton = ContentDialogButton.Close,
        };
        if (await dialog.ShowAsync() == ContentDialogResult.Primary)
        {
            await row.ActAsync();
        }
    }

    private void OnViewModelChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(HomeVersionsViewModel.Rows))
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
    }
}
