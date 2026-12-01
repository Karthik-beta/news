using NewsBoard.Core;
using NewsBoard.Core.Shell;

namespace NewsBoard.Core.Tests;

/// <summary>Links, the high-tier guard and crash-report redaction.</summary>
public sealed class ShellTests
{
    [Theory]
    [InlineData("newsboard://run/r_9a1c", Screen.Runs, "r_9a1c", null)]
    [InlineData("NEWSBOARD://run/0b8f3c2a-1d4e-4f5a-9b6c-7d8e9f0a1b2c", Screen.Runs, "0b8f3c2a-1d4e-4f5a-9b6c-7d8e9f0a1b2c", null)]
    [InlineData("newsboard://gate/r_9a1c/plan", Screen.Desk, "r_9a1c", "plan")]
    [InlineData("newsboard://gate/r_9a1c/report:81", Screen.Desk, "r_9a1c", "report:81")]
    [InlineData("newsboard://screen/credentials", Screen.Credentials, null, null)]
    [InlineData("newsboard://screen/desk/", Screen.Desk, null, null)]
    public void TheThreeLinkShapesNavigate(string text, Screen screen, string? run, string? gate)
    {
        Assert.True(DeepLink.TryParse(text, out var link));
        Assert.Equal(new DeepLink(screen, run, gate), link);
    }

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData("https://run/r_9a1c")]
    [InlineData("newsboard://approve/r_9a1c/plan")]
    [InlineData("newsboard://run/r_9a1c?approve=1")]
    [InlineData("newsboard://run/r_9a1c#x")]
    [InlineData("newsboard://run/R_9A1C")]
    [InlineData("newsboard://run/r_9a1c\n")]
    [InlineData("newsboard://run/r_9a1c/extra")]
    [InlineData("newsboard://run/%72_9a1c")]
    [InlineData("newsboard://gate/r_9a1c")]
    [InlineData("newsboard://gate/r_9a1c/Plan")]
    [InlineData("newsboard://screen/nowhere")]
    [InlineData("newsboard://screen/Desk")]
    public void EverythingElseIsIgnored(string? text) =>
        Assert.False(DeepLink.TryParse(text, out _));

    [Fact]
    public void EveryScreenHasALinkAndThePaneOrderIsTheEnumOrder()
    {
        Assert.Equal(Enum.GetValues<Screen>(), Screens.All.Select(s => s.Screen));
        foreach (var s in Screens.All)
        {
            Assert.True(DeepLink.TryParse("newsboard://screen/" + s.Slug, out var link));
            Assert.Equal(s.Screen, link.Screen);
        }
    }

    [Fact]
    public void HighTierControlsWaitOneSecondAfterEveryDisarm()
    {
        // Without a UI context the guard arms on the timer's own call, so the test can see it at once.
        var context = SynchronizationContext.Current;
        SynchronizationContext.SetSynchronizationContext(null);
        var time = new ManualTime();
        using var guard = new HTierGuard(time);
        SynchronizationContext.SetSynchronizationContext(context);
        Assert.False(guard.IsArmed);
        time.Advance(TimeSpan.FromMilliseconds(999));
        Assert.False(guard.IsArmed);
        time.Advance(TimeSpan.FromMilliseconds(1));
        Assert.True(guard.IsArmed);

        guard.Disarm();
        Assert.False(guard.IsArmed);
        time.Advance(TimeSpan.FromMilliseconds(600));
        guard.Disarm();
        time.Advance(TimeSpan.FromMilliseconds(600));
        Assert.False(guard.IsArmed);
        time.Advance(TimeSpan.FromMilliseconds(400));
        Assert.True(guard.IsArmed);
    }

    [Fact]
    public void AnArmStillQueuedOnTheUiThreadDoesNotSurviveADisarm()
    {
        var context = SynchronizationContext.Current;
        var ui = new QueuedContext();
        SynchronizationContext.SetSynchronizationContext(ui);
        var time = new ManualTime();
        using var guard = new HTierGuard(time);
        SynchronizationContext.SetSynchronizationContext(context);

        // The hold ends while the UI thread is busy, then the UI thread disarms before it reaches the queued arm.
        time.Advance(TimeSpan.FromSeconds(1));
        guard.Disarm();
        ui.Drain();
        Assert.False(guard.IsArmed);

        time.Advance(TimeSpan.FromSeconds(1));
        ui.Drain();
        Assert.True(guard.IsArmed);
    }

    [Theory]
    [InlineData("cannot reach postgres://news:hunter2@localhost:5433/news (refused)", "cannot reach postgres://news:***@localhost:5433/news (refused)")]
    [InlineData("see https://example.com/a@b", "see https://***@b")]
    [InlineData("https://ghp_token@github.com/x.git and postgres://n:p/w?x#y@h:5433/d", "https://***@github.com/x.git and postgres://n:***@h:5433/d")]
    [InlineData("postgres://host/db?sslmode=disable&password=s3cr3t&user=news (refused)", "postgres://host/db?sslmode=disable&password=***&user=news (refused)")]
    [InlineData("Server=h;Password=a+b;Database=news", "Server=h;Password=***;Database=news")]
    [InlineData("password='two words' host=h and db_password=\"q;r\" end", "password=*** host=h and db_password=*** end")]
    [InlineData("password='it''s here' next password=\"a\\\"b c\" end", "password=*** next password=*** end")]
    [InlineData("host=h password = hunter2 user=n PWD=a;Passwd =b c", "host=h password = *** user=n PWD=***;Passwd =*** c")]
    [InlineData("the password is wrong", "the password is wrong")]
    [InlineData("pwd: x, passwords=y", "pwd: x, passwords=***")]
    [InlineData("é password=ü€ é", "é password=*** é")]
    [InlineData("https://h/x?series_id=CPI&mode=1 the key is", "https://h/x?series_id=CPI&mode=1 the key is")]
    public void CrashReportsAreRedactedLikeTheServiceLog(string text, string expected) =>
        Assert.Equal(expected, Redact.Text(text));

    [Theory]
    [InlineData("https://api.stlouisfed.org/fred/series?series_id=CPI&api_key={0}", "series_id=CPI&api_key=***")]
    [InlineData("https://api.bls.gov/publicAPI/v2/x?registrationkey={0}&a=1", "registrationkey=***&a=1")]
    [InlineData("https://apps.bea.gov/api/data/?UserID={0}&method=GetData", "UserID=***&method=GetData")]
    [InlineData("https://h/x?signature={0}&sig={0}", "signature=***&sig=***")]
    [InlineData("https://h/x?API_KEY_V2 = {0}", "API_KEY_V2 = ***")]
    public void SourceKeysNeverReachACrashReport(string address, string kept)
    {
        var text = Redact.Text("GET " + address.Replace("{0}", "SENTINEL-9b1", StringComparison.Ordinal) + " failed");
        Assert.DoesNotContain("SENTINEL-9b1", text, StringComparison.Ordinal);
        Assert.Contains(kept, text, StringComparison.Ordinal);
    }

    /// <summary>A UI thread that runs its posts only when the test says so.</summary>
    private sealed class QueuedContext : SynchronizationContext
    {
        private readonly Queue<(SendOrPostCallback Callback, object? State)> _posts = new();

        public override void Post(SendOrPostCallback d, object? state) => _posts.Enqueue((d, state));

        public void Drain()
        {
            while (_posts.TryDequeue(out var post))
            {
                post.Callback(post.State);
            }
        }
    }

    /// <summary>A clock tests move by hand.</summary>
    private sealed class ManualTime : TimeProvider
    {
        private readonly List<ManualTimer> _timers = [];
        private DateTimeOffset _now = DateTimeOffset.UnixEpoch;

        public override DateTimeOffset GetUtcNow() => _now;

        public override ITimer CreateTimer(TimerCallback callback, object? state, TimeSpan dueTime, TimeSpan period)
        {
            var timer = new ManualTimer(this, callback, state);
            timer.Change(dueTime, period);
            _timers.Add(timer);
            return timer;
        }

        public void Advance(TimeSpan by)
        {
            _now += by;
            foreach (var timer in _timers.Where(t => t.Due <= _now).ToList())
            {
                timer.Fire();
            }
        }

        private sealed class ManualTimer(ManualTime time, TimerCallback callback, object? state) : ITimer
        {
            public DateTimeOffset Due { get; private set; } = DateTimeOffset.MaxValue;

            public bool Change(TimeSpan dueTime, TimeSpan period)
            {
                Due = dueTime == Timeout.InfiniteTimeSpan ? DateTimeOffset.MaxValue : time._now + dueTime;
                return true;
            }

            public void Fire()
            {
                Due = DateTimeOffset.MaxValue;
                callback(state);
            }

            public void Dispose() => Due = DateTimeOffset.MaxValue;

            public ValueTask DisposeAsync()
            {
                Dispose();
                return ValueTask.CompletedTask;
            }
        }
    }
}
