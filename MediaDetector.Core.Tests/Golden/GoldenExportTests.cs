using System.Text.Encodings.Web;
using System.Text.Json;
using MediaDetector.Core.Formatting;
using MediaDetector.Core.Naming;
using MediaDetector.Core.Ytdlp;

namespace MediaDetector.Core.Tests.Golden;

// Dumps what the C# code computes, so the Rust port is checked against it rather than against a reading of it.
public class GoldenExportTests
{
    private static readonly JsonSerializerOptions ReadOptions = new() { PropertyNameCaseInsensitive = true };

    private static readonly JsonSerializerOptions WriteOptions = new()
    {
        WriteIndented = true,
        NewLine = "\n",
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
    };

    [Fact]
    public void ExportGoldenFiles()
    {
        var outputDir = Environment.GetEnvironmentVariable("GOLDEN_OUT");
        if (string.IsNullOrEmpty(outputDir))
        {
            return;
        }

        var repoRoot = new DirectoryInfo(AppContext.BaseDirectory);
        while (repoRoot != null && repoRoot.GetFiles("*.sln").Length == 0)
        {
            repoRoot = repoRoot.Parent;
        }

        Assert.NotNull(repoRoot);
        var inputDir = Path.Combine(repoRoot.FullName, "crates", "media-core", "tests", "golden");
        outputDir = Path.GetFullPath(outputDir, repoRoot.FullName);
        Directory.CreateDirectory(outputDir);

        ExportNames(Path.Combine(inputDir, "names.input.json"), Path.Combine(outputDir, "names.json"));

        var localInput = Path.Combine(inputDir, "names.local.input.json");
        if (File.Exists(localInput))
        {
            ExportNames(localInput, Path.Combine(outputDir, "names.local.json"));
        }

        Write(Path.Combine(outputDir, "display.json"), BuildDisplay());
        Write(Path.Combine(outputDir, "args.json"), BuildArgs());
    }

    private static void Write(string path, object value)
    {
        File.WriteAllText(path, JsonSerializer.Serialize(value, WriteOptions) + "\n");
    }

    private static void ExportNames(string inputPath, string outputPath)
    {
        var sources = JsonSerializer.Deserialize<List<NameSource>>(File.ReadAllText(inputPath), ReadOptions);
        Assert.NotNull(sources);
        Write(outputPath, sources.Select(BuildNameEntry).ToList());
    }

    private static object BuildNameEntry(NameSource source)
    {
        var show = FileNaming.ParseShowTitle(source.Title);
        var split = FileNaming.SplitName(source);
        var downloadStem = FileNaming.DownloadStem(source);
        return new
        {
            input = new
            {
                title = source.Title,
                track = source.Track,
                artist = source.Artist,
                uploader = source.Uploader,
                channel = source.Channel,
            },
            show = show == null ? null : new { track = show.Track, cast = show.Cast },
            clean_title = FileNaming.CleanTitle(source.Title),
            split = new { title = split.Title, artist = split.Artist },
            download_stem = downloadStem,
            raw_stem = FileNaming.RawStem(source),
            sanitize_user_stem = FileNaming.SanitizeUserStem(source.Title),
            output_template = FileNaming.OutputTemplateFor(downloadStem),
            metadata_clean_on = BuildOverride(source, true, null),
            metadata_clean_off = BuildOverride(source, false, null),
            metadata_clean_off_custom = BuildOverride(source, false, " Typed: name "),
        };
    }

    private static object? BuildOverride(NameSource source, bool isCleanNames, string? customTitle)
    {
        var tags = FileNaming.MetadataOverrideFor(source, isCleanNames, customTitle);
        if (tags == null)
        {
            return null;
        }

        return new { title = tags.Value.Title, artist = tags.Value.Artist };
    }

    private static object BuildDisplay()
    {
        double?[] sizes =
        [
            null, 0, -1, 1, 999, 999.5, 1000, 1049, 1050, 1250, 1350, 1450, 9950, 99949, 99950, 99999, 100000,
            100500, 999499, 999500, 1e6, 1_250_000, 1_500_000, 1e9, 2.5e9, 1e12, 1.25e12, 1e15, 1.2345e15,
        ];
        double?[] durations =
        [
            null, 0, -1, 0.5, 1.5, 2.5, 59, 59.4, 59.5, 60, 65, 3599, 3599.5, 3600, 3600.5, 3661, 86400, 360000,
        ];
        string[] paths =
        [
            @"C:\Users\Me\Music\song.m4a", "/home/me/music/song.m4a", "song.m4a", "", @"\song.m4a", "/song.m4a",
            @"C:\a/b\c.m4a", @"C:/a\b/c.m4a", @"C:\dir\", "/", @"D:\Nh\u1EA1c\b\u00E0i.m4a",
        ];
        return new
        {
            format_bytes = sizes.Select(size => new { input = size, expected = DisplayFormat.FormatBytes(size) }),
            format_speed = sizes.Select(size => new { input = size, expected = DisplayFormat.FormatSpeed(size) }),
            format_duration = durations.Select(
                seconds => new { input = seconds, expected = DisplayFormat.FormatDuration(seconds) }),
            parent_dir = paths.Select(path => new { input = path, expected = DisplayFormat.ParentDir(path) }),
        };
    }

    private static object BuildArgs()
    {
        string?[] nodePaths = [null, "", @"C:\tools\node.exe"];
        string[] folderNames =
        [
            "", "   ", "My Playlist", "a/b\\c:d*e?f\"g<h>i|j", "a\u0001b\u001fc", "trailing... ", " . . ", "...",
            "Nh\u1EA1c H\u00E0i.", "name\n",
        ];

        return new
        {
            youtube_access = nodePaths.Select(
                nodePath => new { node = nodePath, args = YtdlpArgs.YouTubeAccess(nodePath) }),
            progress_template = YtdlpArgs.ProgressTemplate(),
            sanitize_folder_name = folderNames.Select(
                folderName => new { input = folderName, expected = FormatArgs.SanitizeFolderName(folderName) }),
        };
    }
}
