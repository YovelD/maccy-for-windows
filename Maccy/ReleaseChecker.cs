using System;
using System.Linq;
using System.Net.Http;
using System.Runtime.Serialization;
using System.Runtime.Serialization.Json;
using System.Text.RegularExpressions;
using System.Threading.Tasks;

namespace Maccy.Windows;

internal sealed class ReleaseChecker
{
    internal const string DefaultRepository = "YovelD/maccy-for-windows";
    internal static string RepositoryFor(string preference) =>
        string.IsNullOrWhiteSpace(preference) ? DefaultRepository : preference.Trim();
    internal static readonly Version Installed = typeof(ReleaseChecker).Assembly.GetName().Version;
    private static readonly HttpClient Http = new() { Timeout = TimeSpan.FromSeconds(15), MaxResponseContentBufferSize = 4 * 1024 * 1024 };
    private readonly Uri api;
    internal ReleaseChecker(Uri api = null) => this.api = api ?? new Uri("https://api.github.com/");
    internal static bool ValidRepository(string value) => Regex.IsMatch(value ?? "", @"\A[A-Za-z0-9_-]+/[A-Za-z0-9_-][A-Za-z0-9._-]*\z");

    [DataContract] private sealed class Release
    {
        [DataMember] public string tag_name { get; set; }
        [DataMember] public bool draft { get; set; }
        [DataMember] public bool prerelease { get; set; }
        [DataMember] public Asset[] assets { get; set; }
    }
    [DataContract] private sealed class Asset { [DataMember] public string name { get; set; } }
    internal async Task<(Version version, Uri page)> Latest(string repository)
    {
        if (!ValidRepository(repository)) throw new ArgumentException(L.T("Enter the Windows release repository (owner/name)."));
        (Version version, Uri page) latest = (null, null);
        for (int page = 1; ; page++)
        {
            using var request = new HttpRequestMessage(HttpMethod.Get, new Uri(api, $"repos/{repository}/releases?per_page=100&page={page}"));
            request.Headers.UserAgent.ParseAdd("Maccy-Windows/" + Installed.ToString(3));
            using var response = await Http.SendAsync(request);
            response.EnsureSuccessStatusCode();
            using var stream = await response.Content.ReadAsStreamAsync();
            var releases = (Release[])new DataContractJsonSerializer(typeof(Release[])).ReadObject(stream);
            foreach (var release in releases)
            {
                if (release.draft || release.prerelease || release.assets?.Any(asset =>
                    string.Equals(asset.name, "Maccy-Windows.zip", StringComparison.OrdinalIgnoreCase)) != true) continue;
                if (!Version.TryParse(release.tag_name?.TrimStart('v','V'), out var version)) continue;
                version = new Version(version.Major, version.Minor, Math.Max(0, version.Build), Math.Max(0, version.Revision));
                if (latest.version == null || version > latest.version)
                    latest = (version, new Uri($"https://github.com/{repository}/releases/tag/{Uri.EscapeDataString(release.tag_name)}"));
            }
            if (releases.Length < 100) return latest;
        }
    }
}
