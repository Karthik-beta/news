using Microsoft.UI.Xaml;

namespace NewsBoard.Desktop.Views;

/// <summary>
/// x:Bind functions: the small conversions XAML needs from view-model values, compiled (no converters, no
/// reflection). They turn values into layout, never into words: words come finished from the view model.
/// </summary>
public static class BindFunctions
{
    /// <summary>A column taking <paramref name="fraction"/> of the space (a meter's filled part).</summary>
    public static GridLength Star(double fraction) => new(Math.Max(fraction, 0), GridUnitType.Star);

    /// <summary>The column after <see cref="Star"/>: the rest.</summary>
    public static GridLength Rest(double fraction) => new(Math.Max(1 - fraction, 0), GridUnitType.Star);

    /// <summary>Visible when <paramref name="value"/> is false.</summary>
    public static Visibility Hidden(bool value) => value ? Visibility.Collapsed : Visibility.Visible;

    /// <summary>Visible when there is text.</summary>
    public static Visibility Shown(string? text) => string.IsNullOrEmpty(text) ? Visibility.Collapsed : Visibility.Visible;

    /// <summary>An answer in <c>type.label</c>, or a refusal in bold ink (never crimson; design/board.md R6).</summary>
    public static Style AnswerStyle(bool refusal) =>
        (Style)Application.Current.Resources[refusal ? "BodyStrongTextBlockStyle" : "NewsLabelTextStyle"];
}
