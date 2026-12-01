using System.Collections.ObjectModel;
using System.ComponentModel;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;
using NewsBoard.Core.Shell;

namespace NewsBoard.Desktop.Views;

/// <summary>The preset list: a project-defined collection type, which CsWinRT needs for a bound collection under Native AOT.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class PresetRows : ObservableCollection<PresetRow>;

/// <summary>The start form's fields, likewise.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class ArgFields : ObservableCollection<ArgField>;

/// <summary>An open form's questions, likewise.</summary>
[WinRT.GeneratedWinRTExposedType]
public sealed partial class FormQuestions : ObservableCollection<FormQuestion>;

/// <summary>Each preset, what it does, its due and heavy markers, and its form.</summary>
public sealed partial class StartRunPage
{
    /// <summary>Builds the page; the view model arrives with the navigation.</summary>
    public StartRunPage() => InitializeComponent();

    /// <summary>The Start a run view model.</summary>
    public StartRunViewModel ViewModel { get; private set; } = null!;

    /// <summary>The presets, copied from the view model.</summary>
    public PresetRows Rows { get; } = new();

    /// <summary>The selected preset's fields.</summary>
    public ArgFields Fields { get; } = new();

    /// <summary>The open form's questions.</summary>
    public FormQuestions Questions { get; } = new();

    /// <inheritdoc/>
    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        ViewModel = (StartRunViewModel)e.Parameter;
        ViewModel.PropertyChanged += OnViewModelChanged;
        FillRows();
        FillSelected();
        FillQuestions();
        Bindings.Update();
        base.OnNavigatedTo(e);
        _ = ViewModel.LoadAsync();
    }

    /// <inheritdoc/>
    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        ViewModel.PropertyChanged -= OnViewModelChanged;
        base.OnNavigatedFrom(e);
    }

    private void OnPresetSelected(object sender, SelectionChangedEventArgs e)
    {
        if (PresetList.SelectedItem is PresetRow row)
        {
            ViewModel.Select(row);
        }
    }

    private void OnStart(object sender, RoutedEventArgs e) => _ = ViewModel.StartAsync();

    private void OnQueue(object sender, RoutedEventArgs e) => _ = ViewModel.QueueAsync();

    private void OnSendForm(object sender, RoutedEventArgs e) => _ = ViewModel.SendFormAsync();

    private void OnViewModelChanged(object? sender, PropertyChangedEventArgs e)
    {
        switch (e.PropertyName)
        {
            case nameof(StartRunViewModel.Rows):
                FillRows();
                break;
            case nameof(StartRunViewModel.Selected):
                FillSelected();
                break;
            case nameof(StartRunViewModel.FormQuestions):
                FillQuestions();
                break;
            default:
                break;
        }
    }

    private void FillRows()
    {
        Rows.Clear();
        foreach (var row in ViewModel.Rows)
        {
            Rows.Add(row);
        }
    }

    private void FillSelected()
    {
        Fields.Clear();
        if (ViewModel.Selected is { } selected)
        {
            foreach (var field in selected.Fields)
            {
                Fields.Add(field);
            }
        }

        if (!ReferenceEquals(PresetList.SelectedItem, ViewModel.Selected))
        {
            PresetList.SelectedItem = ViewModel.Selected;
        }
    }

    private void FillQuestions()
    {
        Questions.Clear();
        foreach (var question in ViewModel.FormQuestions)
        {
            Questions.Add(question);
        }
    }
}
