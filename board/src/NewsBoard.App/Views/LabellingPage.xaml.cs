using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;
using NewsBoard.Core.Shell;
using Windows.System;
using Windows.UI.Core;

namespace NewsBoard.Desktop.Views;

/// <summary>Judge items and story pairs, one at a time, with single-key labels.</summary>
public sealed partial class LabellingPage
{
    /// <summary>Builds the page; the view model arrives with the navigation.</summary>
    public LabellingPage()
    {
        InitializeComponent();
        foreach (var set in LabellingViewModel.Sets)
        {
            SetBar.Items.Add(new SelectorBarItem { Text = set.Title, Tag = set });
        }

        // Keys reach the page only while focus is inside it; start there.
        Loaded += (_, _) => Focus(FocusState.Programmatic);
    }

    /// <summary>The Labelling view model.</summary>
    public LabellingViewModel ViewModel { get; private set; } = null!;

    /// <inheritdoc/>
    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        ViewModel = (LabellingViewModel)e.Parameter;
        SetBar.SelectedItem = SetBar.Items.First(i => Equals(i.Tag, ViewModel.Current));
        Choices.Mark(SetBar, Sans400Swatch.FontFamily, Sans600Swatch.FontFamily);
        SetBar.SelectionChanged += OnSetChanged;
        Bindings.Update();
        base.OnNavigatedTo(e);
        _ = ViewModel.LoadAsync();
    }

    private void OnSetChanged(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        Choices.Mark(sender, Sans400Swatch.FontFamily, Sans600Swatch.FontFamily);
        if (sender.SelectedItem?.Tag is LabelSet set)
        {
            _ = ViewModel.ChooseAsync(set);
        }
    }

    private void OnPass(object sender, RoutedEventArgs e) => Act(ViewModel.LabelAsync(true));

    private void OnFail(object sender, RoutedEventArgs e) => Act(ViewModel.LabelAsync(false));

    private void OnSkip(object sender, RoutedEventArgs e) => Act(ViewModel.SkipAsync());

    // A clicked button is disabled while the label is sent; keep focus on the page so the keys still work.
    private void Act(Task action)
    {
        Focus(FocusState.Programmatic);
        _ = action;
    }

    // design/board.md keyboard map: single keys act only without Ctrl or Alt and never inside a text field.
    private void OnKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.OriginalSource is TextBox || e.Key < VirtualKey.A || e.Key > VirtualKey.Z || IsDown(VirtualKey.Control) || IsDown(VirtualKey.Menu))
        {
            return;
        }

        var key = (char)e.Key;
        if ("PFSDK".Contains(key, StringComparison.Ordinal))
        {
            e.Handled = true;
            _ = ViewModel.PressAsync(key);
        }
    }

    private static bool IsDown(VirtualKey key) =>
        InputKeyboardSource.GetKeyStateForCurrentThread(key).HasFlag(CoreVirtualKeyStates.Down);
}
