using System.Collections.ObjectModel;
using System.ComponentModel;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;
using NewsBoard.Core.Shell;

namespace NewsBoard.Desktop.Views;

/// <summary>The rows the credentials table binds (a project-defined collection, for Native AOT).</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class CredentialRows : ObservableCollection<CredentialRow>;

/// <summary>Credentials: each vault credential's state; set, replace and delete (ADR 0019 section 9).</summary>
public sealed partial class CredentialsPage
{
    private bool _filling;

    /// <summary>Builds the page; the view model arrives with the navigation.</summary>
    public CredentialsPage()
    {
        InitializeComponent();
        Sideways.Freeze(TableScroller, PaperSwatch);
        SelectedRule.Follow(Table);
    }

    /// <summary>The screen's view model.</summary>
    public CredentialsViewModel ViewModel { get; private set; } = null!;

    /// <summary>The table's rows, copied from <see cref="CredentialsViewModel.Rows"/>.</summary>
    public CredentialRows Rows { get; } = new();

    /// <inheritdoc/>
    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        ViewModel = (CredentialsViewModel)e.Parameter;
        ViewModel.PropertyChanged += OnViewModelChanged;
        Bindings.Update();
        Fill();
        _ = ViewModel.RefreshAsync();
        base.OnNavigatedTo(e);
    }

    /// <inheritdoc/>
    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        ViewModel.PropertyChanged -= OnViewModelChanged;
        ValueBox.Password = "";
        base.OnNavigatedFrom(e);
    }

    private void OnViewModelChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(CredentialsViewModel.Rows))
        {
            Fill();
        }
        else if (e.PropertyName == nameof(CredentialsViewModel.Selected) && !Equals(Table.SelectedItem, ViewModel.Selected))
        {
            _filling = true;
            Table.SelectedItem = ViewModel.Selected;
            _filling = false;
        }
    }

    private void Fill()
    {
        _filling = true;
        Rows.Clear();
        foreach (var row in ViewModel.Rows)
        {
            Rows.Add(row);
        }

        Table.SelectedItem = ViewModel.Selected;
        _filling = false;
        Sideways.Place(TableScroller, PaperSwatch);
    }

    private void OnSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_filling)
        {
            ValueBox.Password = "";
            ViewModel.Selected = Table.SelectedItem as CredentialRow;
        }
    }

    // ADR 0019 9.4: read the box once and clear it at once. The value goes straight to the send and is never bound.
    private void OnSet(object sender, RoutedEventArgs e)
    {
        var value = ValueBox.Password;
        ValueBox.Password = "";
        _ = ViewModel.SetAsync(value);
    }

    private void OnDelete(object sender, RoutedEventArgs e) => _ = ConfirmDeleteAsync();

    // design/board.md ContentDialog: the object named, what stops working, and the safe button the default.
    private async Task ConfirmDeleteAsync()
    {
        if (ViewModel.Selected is not { } row)
        {
            return;
        }

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            // Dialogs sit outside Root, in the popup layer: Board's theme, not Windows'.
            RequestedTheme = ActualTheme,
            Style = (Style)Application.Current.Resources["DefaultContentDialogStyle"],
            Title = "Delete " + row.Label + "?",
            Content = "The service removes it from its vault. Stops working: " + row.UsedBy + ". To use it again, enter the value again.",
            PrimaryButtonText = "Delete",
            CloseButtonText = "Keep it",
            DefaultButton = ContentDialogButton.Close,
        };
        if (await dialog.ShowAsync() == ContentDialogResult.Primary)
        {
            await ViewModel.DeleteAsync(row);
        }
    }
}
