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

    /// <summary>Approve is the primary button, except on a plan with nothing to write, where it only ends the run.</summary>
    public static Style ApproveStyle(bool nothingToWrite) =>
        (Style)Application.Current.Resources[nothingToWrite ? "DefaultButtonStyle" : "AccentButtonStyle"];

    /// <summary>A state in a table cell: running or healthy in <c>color.live</c>, any other in ink. The words always
    /// say the state; the colour only repeats it (design/board.md, live states; Karthik's request, 2 Dec 2026).</summary>
    public static Style StateStyle(bool live) =>
        (Style)Application.Current.Resources[live ? "NewsLiveTextStyle" : "BodyTextBlockStyle"];

    /// <summary>The title bar's status words: "Service up" in <c>color.live</c>, any other state in <c>ink-2</c>.</summary>
    public static Style StatusStyle(bool up) =>
        (Style)Application.Current.Resources[up ? "NewsLiveLabelTextStyle" : "NewsQuietLabelTextStyle"];
}
