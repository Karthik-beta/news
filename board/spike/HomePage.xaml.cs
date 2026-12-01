using System;
using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Microsoft.UI.Xaml.Controls;

namespace BoardSpike;

public sealed partial class HomePage : Page
{
    public HomeViewModel ViewModel { get; } = new();

    public HomePage() => InitializeComponent();
}

public partial class HomeViewModel : ObservableObject
{
    [ObservableProperty]
    public partial string Title { get; set; } = "Board";

    [ObservableProperty]
    public partial string Status { get; set; } = "Idle";

    public ObservableCollection<string> Items { get; } = ["Edition", "Frontpage", "Rota"];

    [RelayCommand]
    void Refresh()
    {
        Status = $"Refreshed {DateTime.Now:T}";
        Items.Add($"Run {Items.Count}");
    }
}
