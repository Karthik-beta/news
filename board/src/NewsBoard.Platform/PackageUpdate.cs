using System.Globalization;
using System.Runtime.InteropServices;
using System.Security.Cryptography;

namespace NewsBoard.Platform;

/// <summary>The Win32 side of Settings, Updates: the install folder, a package's signature and a restart after an update.</summary>
public static class PackageUpdate
{
    /// <summary><c>%ProgramFiles%\News</c>, from the known-folder API (never the environment).</summary>
    public static string NewsFolder => Path.Combine(HotlinePipe.ProgramFiles(), "News");

    /// <summary>
    /// The file's Authenticode signature as <c>Get-AuthenticodeSignature</c> reports it: the SHA-256 of the signer
    /// certificate (taken from the same WinVerifyTrust call) as upper-case hex, whether the call returned success,
    /// and its result.
    /// </summary>
    public static unsafe (string? LeafSha256, bool IsValid, string Status) ReadSignature(string path)
    {
        fixed (char* file = path)
        {
            var info = new WinTrustFileInfo { CbStruct = (uint)sizeof(WinTrustFileInfo), FilePath = file };
            var data = new WinTrustData
            {
                CbStruct = (uint)sizeof(WinTrustData),
                UiChoice = NativeMethods.WtdUiNone,
                RevocationChecks = NativeMethods.WtdRevokeNone,
                UnionChoice = NativeMethods.WtdChoiceFile,
                FileInfo = &info,
                StateAction = NativeMethods.WtdStateActionVerify,
                ProvFlags = NativeMethods.WtdRevocationCheckNone,
            };
            var action = NativeMethods.GenericVerifyV2;
            var result = NativeMethods.WinVerifyTrust(-1, ref action, ref data);
            try
            {
                string? leaf = null;
                var provider = NativeMethods.WTHelperProvDataFromStateData(data.StateData);
                var signer = provider == 0 ? null : (CryptProviderSigner*)NativeMethods.WTHelperGetProvSignerFromChain(provider, 0, false, 0);
                if (signer != null && signer->CertChainCount > 0 && signer->CertChain != null && signer->CertChain[0].Cert != null)
                {
                    var cert = signer->CertChain[0].Cert;
                    leaf = Convert.ToHexString(SHA256.HashData(new ReadOnlySpan<byte>(cert->Encoded, (int)cert->EncodedLength)));
                }

                var status = result switch
                {
                    0 => "Valid",
                    unchecked((int)0x800B0100) => "not signed",
                    unchecked((int)0x80096010) => "a bad digest (the file changed after signing)",
                    unchecked((int)0x800B0109) => "signed by an untrusted root",
                    _ => "0x" + result.ToString("X8", CultureInfo.InvariantCulture),
                };
                return (leaf, result == 0, status);
            }
            finally
            {
                data.StateAction = NativeMethods.WtdStateActionClose;
                _ = NativeMethods.WinVerifyTrust(-1, ref action, ref data);
            }
        }
    }

    /// <summary>Asks Windows to start Board again after the package update closes it (RegisterApplicationRestart).</summary>
    public static void RestartAfterUpdate() => Marshal.ThrowExceptionForHR(NativeMethods.RegisterApplicationRestart(null, 0));
}
