using System.Collections.ObjectModel;
using System.ComponentModel;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;
using NewsBoard.Core.Shell;

namespace NewsBoard.Desktop.Views;

/// <summary>The table's rows: a project-defined collection type, which CsWinRT needs for a bound collection under Native AOT.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class DockerRows : ObservableCollection<DockerRow>;

/// <summary>Containers, their state and health; start and stop.</summary>
public sealed partial class DockerPage
{
    /// <summary>Builds the page; the view model arrives with the navigation.</summary>
    public DockerPage() => InitializeComponent();

    /// <summary>The Docker view model.</summary>
    public DockerViewModel ViewModel { get; private set; } = null!;

    /// <summary>What the table shows, copied from the view model's rows.</summary>
    public DockerRows Rows { get; } = new();

    /// <inheritdoc/>
    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        ViewModel = (DockerViewModel)e.Parameter;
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

    private void OnRefresh(object sender, RoutedEventArgs e) => _ = ViewModel.LoadAsync();

    // The row comes from the clicked button's Tag, the same object the dialog's words and the request read.
    private void OnActClick(object sender, RoutedEventArgs e) => _ = ConfirmAndActAsync((DockerRow)((FrameworkElement)sender).Tag);

    private async Task ConfirmAndActAsync(DockerRow row)
    {
        ViewModel.Guard.Disarm();
        if (row.Stops)
        {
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
                CloseButtonText = "Keep running",
                DefaultButton = ContentDialogButton.Close,
            };
            if (await dialog.ShowAsync() != ContentDialogResult.Primary)
            {
                return;
            }
        }

        await row.ActAsync();
    }

    private void OnViewModelChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(DockerViewModel.Rows))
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
