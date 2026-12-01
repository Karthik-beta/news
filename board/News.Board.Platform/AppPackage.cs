namespace News.Board.Platform;

/// <summary>Whether Board runs from its MSIX package (it runs unpackaged in CI's <c>--self-test</c>).</summary>
public static class AppPackage
{
    /// <summary>True when the process has package identity, so <c>ApplicationData</c> exists.</summary>
    public static unsafe bool IsPackaged
    {
        get
        {
            uint length = 0;
            return NativeMethods.GetCurrentPackageFullName(ref length, null) != NativeMethods.AppModelErrorNoPackage;
        }
    }
}
