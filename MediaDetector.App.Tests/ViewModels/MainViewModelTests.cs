using MediaDetector.App.ViewModels;
using MediaDetector.Core.Processes;
using MediaDetector.Core.Services;

namespace MediaDetector.App.Tests.ViewModels;

// No track or format row is ever built here: those view models need a running
// Application for their Dispatcher.
public class MainViewModelTests
{
    private const string PlaylistOnlyUrl = "https://www.youtube.com/playlist?list=PL123";
    private const string VideoInPlaylistUrl = "https://www.youtube.com/watch?v=abc&list=PL123";

    private static async Task<MainViewModel> DetectAsync(
        string url, ExecResult video, ExecResult playlist)
    {
        var detect = new DetectService(
            (args, _) => Task.FromResult(args.Contains("--flat-playlist") ? playlist : video),
            () => "yt-dlp.exe",
            () => null);
        var viewModel = new MainViewModel(detect) { Url = url };
        await viewModel.DetectCommand.ExecuteAsync(null);
        return viewModel;
    }

    private static ExecResult Failed(string message)
    {
        return new ExecResult("", $"ERROR: {message}", 1);
    }

    [Fact]
    public async Task Detect_ShowsThePlaylistError_WhenTheUrlHasNoVideo()
    {
        var viewModel = await DetectAsync(
            PlaylistOnlyUrl, Failed("unused"), Failed("The playlist does not exist"));

        Assert.Equal("The playlist does not exist", viewModel.Error);
        Assert.False(viewModel.Detecting);
    }

    [Fact]
    public async Task Detect_KeepsPlaylistFailureNonFatal_WhenTheVideoWorked()
    {
        var video = new ExecResult("""{"id":"abc","title":"T","formats":[]}""", "", 0);

        var viewModel = await DetectAsync(VideoInPlaylistUrl, video, Failed("playlist broke"));

        Assert.NotNull(viewModel.Media);
        Assert.Null(viewModel.Error);
    }

    [Fact]
    public async Task Detect_KeepsTheVideoError_WhenBothFail()
    {
        var viewModel = await DetectAsync(
            VideoInPlaylistUrl, Failed("video broke"), Failed("playlist broke"));

        Assert.Equal("video broke", viewModel.Error);
    }
}
