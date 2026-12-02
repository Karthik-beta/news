using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace NewsBoard.Desktop.Views;

/// <summary>
/// A row of choices (design/board.md, "A chosen item in a row of choices"): the chosen item gets a 2 epx ink underline
/// and Fira Sans 600, the others neither. The faces come from the page's swatches (typed, which Native AOT can marshal).
/// </summary>
internal static class Choices
{
    /// <summary>Marks <paramref name="bar"/>'s selected item as chosen.</summary>
    public static void Mark(SelectorBar bar, FontFamily regular, FontFamily chosen)
    {
        var rule = new Thickness(0, 0, 0, (double)Application.Current.Resources["NewsBorderSection"]);
        foreach (var item in bar.Items)
        {
            var on = ReferenceEquals(item, bar.SelectedItem);
            item.BorderThickness = on ? rule : default;
            item.FontFamily = on ? chosen : regular;
            AutomationProperties.SetItemStatus(item, on ? "Chosen" : "");
        }
    }
}

/// <summary>
/// A table wider than its pane scrolls sideways inside its own ScrollViewer with its first column fixed (design/board.md,
/// "Below 960 epx"): each element tagged <c>FirstCell</c> moves with the offset and, while it does, covers the cells
/// passing under it with paper.
/// </summary>
internal static class Sideways
{
    /// <summary>Keeps the first column of <paramref name="scroller"/>'s table in place; <paramref name="paper"/> masks it while scrolled.</summary>
    public static void Freeze(ScrollViewer scroller, Brush paper)
    {
        scroller.ViewChanged += (_, _) => Place(scroller, paper);

        // A sideways ScrollViewer measures its content at infinite width, where star columns turn into Auto and each
        // row sizes its own: give the table the pane's width, or its MinWidth when the pane is narrower.
        scroller.SizeChanged += (_, e) =>
        {
            if (scroller.Content is FrameworkElement table)
            {
                table.Width = Math.Max(e.NewSize.Width, table.MinWidth);
            }
        };
    }

    /// <summary>Places the first column for the current offset, for rows drawn since the last scroll.</summary>
    public static void Place(ScrollViewer scroller, Brush paper)
    {
        if (scroller.Content is DependencyObject table)
        {
            Walk(table, scroller.HorizontalOffset, paper);
        }
    }

    private static void Walk(DependencyObject node, double offset, Brush paper)
    {
        if (node is Panel { Tag: "FirstCell" } cell)
        {
            cell.RenderTransform = offset > 0 ? new TranslateTransform { X = offset } : null;
            cell.Background = offset > 0 ? paper : null;
            return;
        }

        var children = VisualTreeHelper.GetChildrenCount(node);
        for (var i = 0; i < children; i++)
        {
            Walk(VisualTreeHelper.GetChild(node, i), offset, paper);
        }
    }
}
