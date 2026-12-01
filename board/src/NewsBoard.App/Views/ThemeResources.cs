using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;

namespace NewsBoard.Desktop.Views;

/// <summary>
/// Token brushes for elements built in code (the time strip), in the theme of the element that shows them. XAML uses
/// <c>{ThemeResource}</c>; code has no element-scoped lookup, so it reads the theme dictionary of NewsTokens.g.xaml
/// itself and redraws on <c>ActualThemeChanged</c>.
/// </summary>
internal static class ThemeResources
{
    // shortcut: a Windows contrast theme reads the Light or Dark brushes here, not the HighContrast ones; switch on
    // AccessibilitySettings.HighContrast when a code-drawn screen must follow a contrast theme.
    public static Brush Brush(FrameworkElement scope, string key)
    {
        var theme = scope.ActualTheme == ElementTheme.Dark ? "Dark" : "Light";
        foreach (var dictionary in Application.Current.Resources.MergedDictionaries)
        {
            if (dictionary.ThemeDictionaries.TryGetValue(theme, out var themed) && themed is ResourceDictionary colours
                && colours.TryGetValue(key, out var value) && value is Brush brush)
            {
                return brush;
            }
        }

        return (Brush)Application.Current.Resources[key];
    }
}
