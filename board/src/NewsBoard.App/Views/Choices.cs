using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;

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
/// The selected row's 2 epx ink rule at its left edge (design/board.md R9) in tables whose rows are not view-model
/// objects (Runs, Credentials): the item template's root is a Grid whose first child is the rule, shown while its
/// container is selected. Fluent's pill is off (NewsStyles.xaml); the presenter draws the wash.
/// </summary>
internal static class SelectedRule
{
    /// <summary>Keeps <paramref name="list"/>'s rules in step with its selection, for recycled rows too.</summary>
    public static void Follow(ListViewBase list)
    {
        list.SelectionChanged += (_, e) =>
        {
            foreach (var item in e.RemovedItems.Concat(e.AddedItems))
            {
                if (list.ContainerFromItem(item) is SelectorItem container)
                {
                    Show(container);
                }
            }
        };
        list.ContainerContentChanging += (_, e) => Show(e.ItemContainer);
    }

    private static void Show(SelectorItem container)
    {
        if (container.ContentTemplateRoot is Grid { Children.Count: > 0 } row && row.Children[0] is Rectangle rule)
        {
            rule.Visibility = container.IsSelected ? Visibility.Visible : Visibility.Collapsed;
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
    /// <summary>
    /// Keeps the first column of <paramref name="scroller"/>'s table in place; <paramref name="paper"/>'s fill masks it
    /// while scrolled. The fill is read at each use: a theme switch gives the swatch the new theme's brush.
    /// </summary>
    public static void Freeze(ScrollViewer scroller, Shape paper)
    {
        scroller.ViewChanged += (_, _) => Place(scroller, paper);

        // After the theme's resources have reached the swatch, so the mask takes the new paper.
        scroller.ActualThemeChanged += (_, _) => scroller.DispatcherQueue.TryEnqueue(() => Place(scroller, paper));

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
    public static void Place(ScrollViewer scroller, Shape paper)
    {
        if (scroller.Content is DependencyObject table)
        {
            Walk(table, scroller.HorizontalOffset, paper.Fill);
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
