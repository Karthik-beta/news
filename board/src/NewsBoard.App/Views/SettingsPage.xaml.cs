using System.Collections.ObjectModel;
using System.ComponentModel;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;
using NewsBoard.Core.Shell;
using NewsBoard.Core.Updates;
using Windows.Storage;

namespace NewsBoard.Desktop.Views;

/// <summary>The Standing rows: a project-defined collection type, which CsWinRT needs for a bound collection under Native AOT.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class SettingRows : ObservableCollection<SettingRow>;

/// <summary>The schedule rows, likewise.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class ScheduleRows : ObservableCollection<ScheduleRow>;

/// <summary>The notification categories, likewise.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class NotifyRows : ObservableCollection<NotifyRow>;

/// <summary>The log lines, likewise.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class ServiceLogRows : ObservableCollection<ServiceLogRow>;

/// <summary><c>ApplicationData.LocalSettings</c>: packaged runs only (unpackaged there is no ApplicationData).</summary>
internal sealed class AppDataStore : ILocalStore
{
    public string? Load(string key) => ApplicationData.Current.LocalSettings.Values[key] as string;

    public void Save(string key, string value) => ApplicationData.Current.LocalSettings.Values[key] = value;

    public void Remove(string key) => ApplicationData.Current.LocalSettings.Values.Remove(key);
}

/// <summary>Appearance, notification categories, Standing, Rota's schedules, and the service's status and log.</summary>
public sealed partial class SettingsPage
{
    /// <summary>Builds the page; the view model arrives with the navigation.</summary>
    public SettingsPage() => InitializeComponent();

    /// <summary>The Settings view model.</summary>
    public SettingsViewModel ViewModel { get; private set; } = null!;

    /// <summary>The Updates section's view model.</summary>
    public UpdatesViewModel Updates { get; private set; } = null!;

    /// <summary>The Standing rows, copied from the view model.</summary>
    public SettingRows Settings { get; } = new();

    /// <summary>The schedule rows, copied from the view model.</summary>
    public ScheduleRows Schedules { get; } = new();

    /// <summary>The notification rows, copied from the view model.</summary>
    public NotifyRows Notifications { get; } = new();

    /// <summary>The log lines, copied from the view model.</summary>
    public ServiceLogRows Log { get; } = new();

    /// <inheritdoc/>
    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        var shell = (ShellViewModel)e.Parameter;
        ViewModel = shell.Settings;
        Updates = shell.Updates;
        ViewModel.PropertyChanged += OnViewModelChanged;
        Updates.PropertyChanged += OnUpdatesChanged;
        Fill();
        Bindings.Update();
        base.OnNavigatedTo(e);
        Sections.SelectedItem = Sections.Items[0];
        ThemeBar.SelectedItem = ThemeBar.Items.First(i => (string)i.Tag == ViewModel.Theme);
        _ = ViewModel.LoadAsync();
    }

    /// <inheritdoc/>
    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        ViewModel.PropertyChanged -= OnViewModelChanged;
        Updates.PropertyChanged -= OnUpdatesChanged;
        base.OnNavigatedFrom(e);
    }

    // An update's step, answer and refusal are live regions, announced only when told (WinUI does not watch the text).
    private void OnUpdatesChanged(object? sender, PropertyChangedEventArgs e)
    {
        UIElement? changed = e.PropertyName switch
        {
            nameof(UpdatesViewModel.Answer) => UpdatesAnswer,
            nameof(UpdatesViewModel.Refusal) => UpdatesRefusal,
            _ => null,
        };
        if (changed is not null && changed.Visibility == Visibility.Visible)
        {
            FrameworkElementAutomationPeer.CreatePeerForElement(changed).RaiseAutomationEvent(AutomationEvents.LiveRegionChanged);
        }
    }

    private void OnSectionChanged(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        Choices.Mark(sender, Sans400Swatch.FontFamily, Sans600Swatch.FontFamily);
        var tag = sender.SelectedItem?.Tag as string;
        AppearancePanel.Visibility = Show(tag == "appearance");
        NotificationsPanel.Visibility = Show(tag == "notifications");
        StandingPanel.Visibility = Show(tag == "standing");
        SchedulesPanel.Visibility = Show(tag == "schedules");
        ServicePanel.Visibility = Show(tag == "service");
        UpdatesPanel.Visibility = Show(tag == "updates");
    }

    private void OnThemeChanged(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        Choices.Mark(sender, Sans400Swatch.FontFamily, Sans600Swatch.FontFamily);
        if (sender.SelectedItem?.Tag is string theme)
        {
            ViewModel.SetTheme(theme);
            ApplyTheme();
        }
    }

#if FIXTURE
    // The screenshot harness's live theme switch: the Theme bar's own path (the saved choice, then the window's theme).
    internal void SelectTheme(string theme) => ThemeBar.SelectedItem = ThemeBar.Items.First(i => (string)i.Tag == theme);

    // The screenshot harness's --updates: one section, chosen on the Sections bar as a click would.
    internal void ShowSection(string tag) => Sections.SelectedItem = Sections.Items.First(i => (string)i.Tag == tag);
#endif

    private void ApplyTheme()
    {
        if (XamlRoot?.Content is FrameworkElement root)
        {
            root.RequestedTheme = ViewModel.Theme switch
            {
                "light" => ElementTheme.Light,
                "dark" => ElementTheme.Dark,
                _ => ElementTheme.Default,
            };
        }
    }

    private static Visibility Show(bool visible) => visible ? Visibility.Visible : Visibility.Collapsed;

    private void OnViewModelChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(SettingsViewModel.Settings) or nameof(SettingsViewModel.Schedules)
            or nameof(SettingsViewModel.Notifications) or nameof(SettingsViewModel.Log))
        {
            Fill();
        }
    }

    private void Fill()
    {
        Settings.Clear();
        foreach (var row in ViewModel.Settings)
        {
            Settings.Add(row);
        }

        Schedules.Clear();
        foreach (var row in ViewModel.Schedules)
        {
            Schedules.Add(row);
        }

        Notifications.Clear();
        foreach (var row in ViewModel.Notifications)
        {
            Notifications.Add(row);
        }

        Log.Clear();
        foreach (var row in ViewModel.Log)
        {
            Log.Add(row);
        }
    }
}
