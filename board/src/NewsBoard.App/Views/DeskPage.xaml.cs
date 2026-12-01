using Microsoft.UI.Xaml.Navigation;
using NewsBoard.Core.Shell;

namespace NewsBoard.Desktop.Views;

/// <summary>The Desk, the default screen.</summary>
public sealed partial class DeskPage
{
    /// <summary>Builds the page; the view model arrives with the navigation.</summary>
    public DeskPage() => InitializeComponent();

    /// <summary>The Desk's view model.</summary>
    public DeskViewModel ViewModel { get; private set; } = new();

    /// <inheritdoc/>
    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        ViewModel = (DeskViewModel)e.Parameter;
        Bindings.Update();
        base.OnNavigatedTo(e);
    }
}
