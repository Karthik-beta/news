using Microsoft.UI.Xaml.Navigation;

namespace NewsBoard.Desktop.Views;

/// <summary>A screen that is not built yet: its heading only.</summary>
public sealed partial class PlaceholderPage
{
    /// <summary>Builds the page.</summary>
    public PlaceholderPage() => InitializeComponent();

    /// <inheritdoc/>
    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        Heading.Text = e.Parameter as string ?? "";
        base.OnNavigatedTo(e);
    }
}
