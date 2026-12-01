using System;
using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Microsoft.UI.Xaml.Controls;

namespace BoardSpike;

public sealed partial class HomePage : Page
{
    public HomeViewModel ViewModel { get; } = new();

    public HomePage()
    {
        InitializeComponent();
#if !NO_LIST
        ItemsList.ItemsSource = ViewModel.Items; // under Native AOT this throws E_INVALIDARG
#endif
    }
}

public partial class HomeViewModel : ObservableObject
{
    [ObservableProperty]
    public partial string Title { get; set; } = "Board";

    [ObservableProperty]
    public partial string Status { get; set; } = "Idle";

    public ItemList Items { get; } = ["Edition", "Frontpage", "Rota"];

    [RelayCommand]
    void Refresh()
    {
        Status = $"Refreshed {DateTime.Now:T}";
        Items.Add($"Run {Items.Count}");
    }
}

// AOT: a project-defined partial type lets CsWinRT generate the CCW vtable that x:Bind's ItemsSource needs;
// a bare ObservableCollection<string> fails with E_INVALIDARG under Native AOT.
[WinRT.GeneratedWinRTExposedType]
public sealed partial class ItemList : ObservableCollection<string>;
