using System.Globalization;
using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;

namespace NewsBoard.Core.Shell;

/// <summary>
/// One Standing key as an editable row (design/board.md W12: rows under rules). A class with get and set properties,
/// not a record: the XAML compiler cannot bind init-only properties. Booleans edit as a switch, everything else as
/// text that is checked before it is sent; an empty box sends null, which clears the setting.
/// </summary>
public sealed class SettingRow : ObservableObject
{
    private readonly SettingsViewModel _owner;
    private readonly string _original;
    private string _text;
    private string _error = "";

    internal SettingRow(SettingsViewModel owner, StandingItem item)
    {
        _owner = owner;
        Key = item.Key;
        ContractType = item.Type;
        Doc = item.Doc;
        IsBool = item.Type == "boolean";
        ValueName = "Value of " + item.Key;
        Detail = DetailOf(item);
        _original = Show(item.Value);
        _text = _original;
    }

    /// <summary>The Standing key, such as <c>quiet_hours.start</c>.</summary>
    public string Key { get; }

    /// <summary>What the service says the key does.</summary>
    public string Doc { get; }

    /// <summary>Default, allowed values and range, as one line.</summary>
    public string Detail { get; }

    /// <summary>The control's accessible name: "Value of chief.stall_minutes".</summary>
    public string ValueName { get; }

    /// <summary>Whether the value is a switch.</summary>
    public bool IsBool { get; }

    /// <summary>Whether the value is a text box.</summary>
    public bool IsText => !IsBool;

    /// <summary>The key's contract type.</summary>
    public string ContractType { get; }

    /// <summary>The text box's content.</summary>
    public string ValueText
    {
        get => _text;
        set
        {
            if (SetProperty(ref _text, value))
            {
                Error = "";
                OnPropertyChanged(nameof(BoolValue));
                _owner.Touch();
            }
        }
    }

    /// <summary>The switch's state.</summary>
    public bool BoolValue
    {
        get => _text == "true";
        set => ValueText = value ? "true" : "false";
    }

    /// <summary>Why the value cannot be sent, under the field; empty when it can.</summary>
    public string Error
    {
        get => _error;
        private set
        {
            if (SetProperty(ref _error, value))
            {
                OnPropertyChanged(nameof(HasError));
            }
        }
    }

    /// <summary>Whether <see cref="Error"/> shows.</summary>
    public bool HasError => _error.Length > 0;

    internal bool IsChanged => _text != _original;

    internal static string Show(JsonElement value) => value.ValueKind switch
    {
        JsonValueKind.String => value.GetString() ?? "",
        JsonValueKind.Null or JsonValueKind.Undefined => "",
        _ => value.GetRawText(),
    };

    /// <summary>The value as raw JSON for <c>standing.set</c>; false, with <see cref="Error"/> set, when it is not valid.</summary>
    internal bool TryBuild(out string json)
    {
        json = "null";
        var text = _text.Trim();
        if (text.Length == 0)
        {
            return true;
        }

        switch (ContractType)
        {
            case "integer" or "tokens":
                if (long.TryParse(text, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out var whole))
                {
                    json = whole.ToString(CultureInfo.InvariantCulture);
                    return true;
                }

                Error = "Enter a whole number, such as 45.";
                return false;
            case "decimal":
                if (decimal.TryParse(text, NumberStyles.AllowLeadingSign | NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture, out var number))
                {
                    json = number.ToString(CultureInfo.InvariantCulture);
                    return true;
                }

                Error = "Enter a number, such as 0.5.";
                return false;
            case "boolean":
                json = text;
                return true;
            default:
                json = "\"" + JsonEncodedText.Encode(text).ToString() + "\"";
                return true;
        }
    }

    private static string DetailOf(StandingItem item)
    {
        var parts = new List<string> { "Default " + (Show(item.Default) is { Length: > 0 } d ? d : "none") };
        if (item.Choices is { Count: > 0 } choices)
        {
            parts.Add("one of " + string.Join(", ", choices));
        }

        if (item.Min is { } min && item.Max is { } max)
        {
            parts.Add("from " + NewsFormat.Whole(min) + " to " + NewsFormat.Whole(max));
        }
        else if (item.Min is { } atLeast)
        {
            parts.Add("at least " + NewsFormat.Whole(atLeast));
        }
        else if (item.Max is { } atMost)
        {
            parts.Add("at most " + NewsFormat.Whole(atMost));
        }

        return string.Join(", ", parts);
    }
}

/// <summary>One Rota schedule, the Standing key <c>schedules.&lt;id&gt;</c>: its cron line and whether it runs.</summary>
public sealed class ScheduleRow : ObservableObject
{
    private readonly SettingsViewModel _owner;
    private readonly string _originalCron;
    private readonly bool _originalEnabled;
    private readonly string _args;
    private string _cron;
    private bool _enabled;
    private string _error = "";

    internal ScheduleRow(SettingsViewModel owner, StandingItem item)
    {
        _owner = owner;
        Key = item.Key;
        Id = item.Key.StartsWith("schedules.", StringComparison.Ordinal) ? item.Key["schedules.".Length..] : item.Key;
        Preset = Text(item.Value, "preset");
        _args = item.Value.ValueKind == JsonValueKind.Object && item.Value.TryGetProperty("args", out var args) ? args.GetRawText() : "{}";
        _originalCron = Text(item.Value, "cron");
        _cron = _originalCron;
        _originalEnabled = item.Value.ValueKind == JsonValueKind.Object
            && item.Value.TryGetProperty("enabled", out var enabled)
            && enabled.ValueKind == JsonValueKind.True;
        _enabled = _originalEnabled;
        CronName = "Cron line of schedule " + Id;
        EnabledName = "Run schedule " + Id;
        Summary = _args == "{}" ? "Preset " + Preset : "Preset " + Preset + ", arguments " + _args;
    }

    /// <summary>The full Standing key.</summary>
    public string Key { get; }

    /// <summary>The schedule's id.</summary>
    public string Id { get; }

    /// <summary>The preset it starts, and its arguments when it has any.</summary>
    public string Summary { get; }

    /// <summary>The preset id.</summary>
    public string Preset { get; }

    /// <summary>The cron box's accessible name.</summary>
    public string CronName { get; }

    /// <summary>The switch's accessible name.</summary>
    public string EnabledName { get; }

    /// <summary>Five cron fields, evaluated in Rota's time zone.</summary>
    public string Cron
    {
        get => _cron;
        set
        {
            if (SetProperty(ref _cron, value))
            {
                Error = "";
                _owner.Touch();
            }
        }
    }

    /// <summary>Whether Rota considers it.</summary>
    public bool Enabled
    {
        get => _enabled;
        set
        {
            if (SetProperty(ref _enabled, value))
            {
                _owner.Touch();
            }
        }
    }

    /// <summary>Why the cron line cannot be sent; empty when it can.</summary>
    public string Error
    {
        get => _error;
        private set
        {
            if (SetProperty(ref _error, value))
            {
                OnPropertyChanged(nameof(HasError));
            }
        }
    }

    /// <summary>Whether <see cref="Error"/> shows.</summary>
    public bool HasError => _error.Length > 0;

    internal bool IsChanged => _cron != _originalCron || _enabled != _originalEnabled;

    /// <summary>The schedule as raw JSON, the contract's <c>{preset, args, cron, enabled}</c>.</summary>
    internal bool TryBuild(out string json)
    {
        json = "";
        var cron = _cron.Trim();
        if (cron.Split(' ', StringSplitOptions.RemoveEmptyEntries).Length != 5)
        {
            Error = "A schedule has five fields: minute, hour, day of month, month, day of week.";
            return false;
        }

        json = "{\"preset\":\"" + JsonEncodedText.Encode(Preset).ToString() + "\",\"args\":" + _args
            + ",\"cron\":\"" + JsonEncodedText.Encode(cron).ToString() + "\",\"enabled\":" + (_enabled ? "true" : "false") + "}";
        return true;
    }

    private static string Text(JsonElement value, string name) =>
        value.ValueKind == JsonValueKind.Object && value.TryGetProperty(name, out var p) && p.ValueKind == JsonValueKind.String ? p.GetString() ?? "" : "";
}

/// <summary>One notification category, kept on this laptop only (ADR 0019 section 4).</summary>
public sealed class NotifyRow
{
    private readonly SettingsViewModel _owner;
    private bool _isOn;

    internal NotifyRow(SettingsViewModel owner, string key, string title, bool isOn)
    {
        _owner = owner;
        Key = key;
        Title = title;
        Name = "Notify about " + title;
        _isOn = isOn;
    }

    /// <summary>The local setting's name.</summary>
    public string Key { get; }

    /// <summary>"Gates waiting".</summary>
    public string Title { get; }

    /// <summary>The switch's accessible name.</summary>
    public string Name { get; }

    /// <summary>Whether Board raises a toast for the category.</summary>
    public bool IsOn
    {
        get => _isOn;
        set
        {
            if (_isOn != value)
            {
                _isOn = value;
                _owner.SetNotify(this);
            }
        }
    }
}

/// <summary>One line of the service log as finished strings.</summary>
public sealed class ServiceLogRow
{
    internal ServiceLogRow(LogLine line, DateTimeOffset now, TimeZoneInfo zone)
    {
        Time = NewsFormat.Time(DateTimeOffset.Parse(line.At, CultureInfo.InvariantCulture), now, zone);
        Level = line.Level switch
        {
            "error" => "Error",
            "warn" => "Warning",
            _ => "Info",
        };
        Target = line.Target;
        Message = line.Message;
    }

    /// <summary>When it was logged.</summary>
    public string Time { get; }

    /// <summary>Info, Warning or Error, in words.</summary>
    public string Level { get; }

    /// <summary>The part of the service that logged it.</summary>
    public string Target { get; }

    /// <summary>The line.</summary>
    public string Message { get; }
}
