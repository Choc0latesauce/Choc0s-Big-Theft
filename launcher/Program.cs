using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Pipes;
using System.Reflection;
using System.Runtime.Serialization;
using System.Runtime.Serialization.Json;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Shapes;
using Microsoft.Win32;

#if CBT_VENDOR_AMD
[assembly: AssemblyTitle("Choc0's Big Theft (CBT) — AMD Edition")]
[assembly: AssemblyDescription("Choc0's Big Theft (CBT) Launcher — AMD Edition")]
#elif CBT_VENDOR_NVIDIA_4090
[assembly: AssemblyTitle("Choc0's Big Theft (CBT) — 7950X + 4090 Edition")]
[assembly: AssemblyDescription("Choc0's Big Theft (CBT) Launcher — 7950X + RTX 4090 Edition")]
#elif CBT_VENDOR_NVIDIA
[assembly: AssemblyTitle("Choc0's Big Theft (CBT) — NVIDIA Edition")]
[assembly: AssemblyDescription("Choc0's Big Theft (CBT) Launcher — NVIDIA Edition")]
#else
[assembly: AssemblyTitle("Choc0's Big Theft (CBT) Launcher")]
[assembly: AssemblyDescription("Choc0's Big Theft (CBT) Launcher")]
#endif
[assembly: AssemblyCompany("choc0")]
[assembly: AssemblyProduct("Choc0's Big Theft")]
[assembly: AssemblyCopyright("Copyright (c) choc0")]
[assembly: AssemblyVersion("1.1.2.0")]
[assembly: AssemblyFileVersion("1.1.2.0")]

namespace CbtLauncher
{
    [DataContract]
    public sealed class LauncherConfig
    {
        [DataMember] public string GameExe { get; set; }
        [DataMember] public string CacheDir { get; set; }
        [DataMember] public string DataDir { get; set; }
        [DataMember] public string ConsoleProfile { get; set; }
        [DataMember] public string Resolution { get; set; }
        [DataMember] public string UpscalerQuality { get; set; }
        [DataMember] public string FrameGen { get; set; }
        [DataMember] public string FgBackend { get; set; }
        [DataMember] public string FpsCap { get; set; }
        [DataMember] public string InputMode { get; set; }
        [DataMember] public bool SkipIntro { get; set; }
        [DataMember] public bool DynamicVram { get; set; }
        [DataMember] public bool AntiLag2 { get; set; }
        [DataMember] public bool PerfOverlay { get; set; }
        [DataMember] public bool HideConsole { get; set; }
        [DataMember] public bool HardwareRt { get; set; }
        [DataMember] public bool DiscordEnabled { get; set; }
        [DataMember] public string DiscordAppId { get; set; }
        [DataMember] public string DiscordDetails { get; set; }
        [DataMember] public string DiscordImageKey { get; set; }

        public const string AppVersion = "v1.1.2";
        public const string DefaultDiscordAppId = "1582434484433981584";

        public static LauncherConfig CreateDefaults()
        {
            string localApp = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            string baseDir = AppDomain.CurrentDomain.BaseDirectory;
            string defaultGameExe = "";
            string besideExe = System.IO.Path.Combine(baseDir, "game_scarlett_master.exe");
            if (File.Exists(besideExe))
            {
                defaultGameExe = besideExe;
            }
            string defaultCache = System.IO.Path.Combine(localApp, "cbt", "cache");
            string defaultData = System.IO.Path.Combine(localApp, "cbt", "data");

#if CBT_VENDOR_NVIDIA_4090
            string defaultUpscaler = "quality";
            string defaultFg = "auto";
            bool defaultAntiLag = false;
            bool defaultDynamicVram = false;
#elif CBT_VENDOR_NVIDIA
            string defaultUpscaler = "balanced";
            string defaultFg = "auto";
            bool defaultAntiLag = false;
            bool defaultDynamicVram = true;
#else
            string defaultUpscaler = "balanced";
            string defaultFg = "fsr";
            bool defaultAntiLag = true;
            bool defaultDynamicVram = true;
#endif
            return new LauncherConfig
            {
                GameExe = defaultGameExe,
                CacheDir = defaultCache,
                DataDir = defaultData,
                ConsoleProfile = "Series X",
                Resolution = "1440p",
                UpscalerQuality = defaultUpscaler,
                FrameGen = "2",
                FgBackend = defaultFg,
                FpsCap = "default",
                InputMode = "Auto (Pad + M&K)",
                SkipIntro = true,
                DynamicVram = defaultDynamicVram,
                AntiLag2 = defaultAntiLag,
                PerfOverlay = false,
                HideConsole = true,
                HardwareRt = true,
                DiscordEnabled = true,
                DiscordAppId = DefaultDiscordAppId,
                DiscordDetails = "Exploring Leonida",
                DiscordImageKey = "cover",
            };
        }
    }

    /// Zero-dependency Discord Rich Presence IPC client over Windows named pipes (discord-ipc-0..9).
    public sealed class DiscordRpcClient : IDisposable
    {
        private readonly object _lock = new object();
        private NamedPipeClientStream _pipe;
        private int _pid;

        public bool ConnectAndSet(string appId, int pid, string details, string state, string imageKey, out string error)
        {
            error = null;
            if (string.IsNullOrWhiteSpace(appId))
            {
                error = "Enter a Discord Application ID first";
                return false;
            }
            lock (_lock)
            {
                DisposePipeLocked();
                _pid = pid;
                for (int i = 0; i < 10; i++)
                {
                    NamedPipeClientStream candidate = null;
                    try
                    {
                        candidate = new NamedPipeClientStream(".", "discord-ipc-" + i, PipeDirection.InOut, PipeOptions.None);
                        candidate.Connect(150);
                        _pipe = candidate;
                        break;
                    }
                    catch
                    {
                        if (candidate != null) try { candidate.Dispose(); } catch { }
                    }
                }
                if (_pipe == null || !_pipe.IsConnected)
                {
                    error = "Discord desktop app not detected";
                    return false;
                }
                try
                {
                    SendFrameLocked(0, "{\"v\":1,\"client_id\":\"" + JsonEsc(appId.Trim()) + "\"}");
                    ReadFrameLocked();
                    long epoch = (long)(DateTime.UtcNow - new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc)).TotalSeconds;
                    var sb = new StringBuilder();
                    sb.Append("{\"cmd\":\"SET_ACTIVITY\",\"args\":{\"pid\":").Append(pid).Append(",\"activity\":{");
                    sb.Append("\"details\":\"").Append(JsonEsc(string.IsNullOrWhiteSpace(details) ? "Exploring Leonida" : details)).Append("\",");
                    sb.Append("\"state\":\"").Append(JsonEsc(state ?? "Choc0's Big Theft (CBT)")).Append("\",");
                    sb.Append("\"timestamps\":{\"start\":").Append(epoch).Append("}");
                    if (!string.IsNullOrWhiteSpace(imageKey))
                    {
                        sb.Append(",\"assets\":{\"large_image\":\"").Append(JsonEsc(imageKey.Trim()))
                          .Append("\",\"large_text\":\"Choc0's Big Theft (CBT)\"}");
                    }
                    sb.Append("}},\"nonce\":\"").Append(Guid.NewGuid().ToString("N")).Append("\"}");
                    SendFrameLocked(1, sb.ToString());
                    ReadFrameLocked();
                    return true;
                }
                catch (Exception ex)
                {
                    DisposePipeLocked();
                    error = ex.Message;
                    return false;
                }
            }
        }

        public void Clear()
        {
            lock (_lock)
            {
                if (_pipe != null && _pipe.IsConnected)
                {
                    try
                    {
                        string payload = "{\"cmd\":\"SET_ACTIVITY\",\"args\":{\"pid\":" + _pid + "},\"nonce\":\"" + Guid.NewGuid().ToString("N") + "\"}";
                        SendFrameLocked(1, payload);
                    }
                    catch { }
                }
                DisposePipeLocked();
            }
        }

        public void Dispose()
        {
            Clear();
        }

        private void DisposePipeLocked()
        {
            if (_pipe != null)
            {
                try { _pipe.Dispose(); } catch { }
                _pipe = null;
            }
        }

        private void SendFrameLocked(int opcode, string json)
        {
            byte[] payload = Encoding.UTF8.GetBytes(json);
            byte[] header = new byte[8];
            Buffer.BlockCopy(BitConverter.GetBytes(opcode), 0, header, 0, 4);
            Buffer.BlockCopy(BitConverter.GetBytes(payload.Length), 0, header, 4, 4);
            _pipe.Write(header, 0, 8);
            _pipe.Write(payload, 0, payload.Length);
            _pipe.Flush();
        }

        private void ReadFrameLocked()
        {
            byte[] header = new byte[8];
            if (!ReadExactLocked(header, 8)) return;
            int len = BitConverter.ToInt32(header, 4);
            if (len <= 0 || len > 65536) return;
            byte[] body = new byte[len];
            ReadExactLocked(body, len);
        }

        private bool ReadExactLocked(byte[] buf, int count)
        {
            int off = 0;
            while (off < count)
            {
                int n = _pipe.Read(buf, off, count - off);
                if (n <= 0) return false;
                off += n;
            }
            return true;
        }

        private static string JsonEsc(string s)
        {
            if (string.IsNullOrEmpty(s)) return "";
            return s.Replace("\\", "\\\\").Replace("\"", "\\\"").Replace("\r", "").Replace("\n", " ");
        }
    }

    public static class Program
    {
        private const string ThemeXaml = @"
<ResourceDictionary xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                    xmlns:x=""http://schemas.microsoft.com/winfx/2006/xaml"">

    <!-- Dark flat ComboBox with zero Aero white-box leakage -->
    <ControlTemplate x:Key=""CbtComboToggle"" TargetType=""ToggleButton"">
        <Grid>
            <Grid.ColumnDefinitions>
                <ColumnDefinition />
                <ColumnDefinition Width=""30"" />
            </Grid.ColumnDefinitions>
            <Border x:Name=""Border"" Grid.ColumnSpan=""2"" CornerRadius=""4""
                    Background=""#181820"" BorderBrush=""#2E2E3D"" BorderThickness=""1"" />
            <Path x:Name=""Arrow"" Grid.Column=""1"" Fill=""#B8BCD0""
                  HorizontalAlignment=""Center"" VerticalAlignment=""Center""
                  Data=""M 0 0 L 4.5 5 L 9 0 Z"" />
        </Grid>
        <ControlTemplate.Triggers>
            <Trigger Property=""IsMouseOver"" Value=""True"">
                <Setter TargetName=""Border"" Property=""BorderBrush"" Value=""#F43F7A"" />
                <Setter TargetName=""Arrow"" Property=""Fill"" Value=""#FFFFFF"" />
            </Trigger>
            <Trigger Property=""IsChecked"" Value=""True"">
                <Setter TargetName=""Border"" Property=""BorderBrush"" Value=""#22D3EE"" />
            </Trigger>
        </ControlTemplate.Triggers>
    </ControlTemplate>

    <Style TargetType=""ComboBox"">
        <Setter Property=""Foreground"" Value=""#F5F6FA"" />
        <Setter Property=""Background"" Value=""#181820"" />
        <Setter Property=""FontFamily"" Value=""Bahnschrift"" />
        <Setter Property=""FontSize"" Value=""13.5"" />
        <Setter Property=""Height"" Value=""34"" />
        <Setter Property=""SnapsToDevicePixels"" Value=""True"" />
        <Setter Property=""Template"">
            <Setter.Value>
                <ControlTemplate TargetType=""ComboBox"">
                    <Grid>
                        <ToggleButton Name=""ToggleButton""
                                      Template=""{StaticResource CbtComboToggle}""
                                      Focusable=""False""
                                      IsChecked=""{Binding Path=IsDropDownOpen, Mode=TwoWay, RelativeSource={RelativeSource TemplatedParent}}""
                                      ClickMode=""Press"" />
                        <ContentPresenter Name=""ContentSite"" IsHitTestVisible=""False""
                                          Content=""{TemplateBinding SelectionBoxItem}""
                                          ContentTemplate=""{TemplateBinding SelectionBoxItemTemplate}""
                                          Margin=""12,0,30,0"" VerticalAlignment=""Center"" HorizontalAlignment=""Left"" />
                        <Popup Name=""Popup"" Placement=""Bottom"" IsOpen=""{TemplateBinding IsDropDownOpen}""
                               AllowsTransparency=""True"" Focusable=""False"" PopupAnimation=""Fade"">
                            <Grid Name=""DropDown"" SnapsToDevicePixels=""True""
                                  MinWidth=""{TemplateBinding ActualWidth}"" MaxHeight=""240"">
                                <Border x:Name=""DropDownBorder"" Margin=""0,4,0,0"" CornerRadius=""4""
                                        Background=""#14141B"" BorderThickness=""1"" BorderBrush=""#353548"">
                                    <ScrollViewer Margin=""2"" SnapsToDevicePixels=""True"">
                                        <StackPanel IsItemsHost=""True"" KeyboardNavigation.DirectionalNavigation=""Contained"" />
                                    </ScrollViewer>
                                </Border>
                            </Grid>
                        </Popup>
                    </Grid>
                </ControlTemplate>
            </Setter.Value>
        </Setter>
    </Style>

    <Style TargetType=""ComboBoxItem"">
        <Setter Property=""Foreground"" Value=""#E2E4EE"" />
        <Setter Property=""Background"" Value=""Transparent"" />
        <Setter Property=""FontFamily"" Value=""Bahnschrift"" />
        <Setter Property=""FontSize"" Value=""13.5"" />
        <Setter Property=""Padding"" Value=""10,7"" />
        <Setter Property=""Template"">
            <Setter.Value>
                <ControlTemplate TargetType=""ComboBoxItem"">
                    <Border x:Name=""Bd"" Background=""{TemplateBinding Background}"" Padding=""{TemplateBinding Padding}"" CornerRadius=""3"">
                        <ContentPresenter />
                    </Border>
                    <ControlTemplate.Triggers>
                        <Trigger Property=""IsHighlighted"" Value=""True"">
                            <Setter TargetName=""Bd"" Property=""Background"" Value=""#F5F6FA"" />
                            <Setter Property=""Foreground"" Value=""#0D0D12"" />
                        </Trigger>
                        <Trigger Property=""IsSelected"" Value=""True"">
                            <Setter Property=""Foreground"" Value=""#22D3EE"" />
                        </Trigger>
                    </ControlTemplate.Triggers>
                </ControlTemplate>
            </Setter.Value>
        </Setter>
    </Style>

    <!-- Sleek pill toggle switch -->
    <Style x:Key=""CbtSwitch"" TargetType=""ToggleButton"">
        <Setter Property=""Width"" Value=""42"" />
        <Setter Property=""Height"" Value=""22"" />
        <Setter Property=""Cursor"" Value=""Hand"" />
        <Setter Property=""Template"">
            <Setter.Value>
                <ControlTemplate TargetType=""ToggleButton"">
                    <Grid>
                        <Border x:Name=""Track"" CornerRadius=""11"" Background=""#262633"" BorderBrush=""#3A3A4E"" BorderThickness=""1"" />
                        <Ellipse x:Name=""Knob"" Width=""16"" Height=""16"" Fill=""#B4B8CC""
                                 HorizontalAlignment=""Left"" VerticalAlignment=""Center"" Margin=""3,0,0,0"" />
                    </Grid>
                    <ControlTemplate.Triggers>
                        <Trigger Property=""IsChecked"" Value=""True"">
                            <Setter TargetName=""Track"" Property=""Background"" Value=""#F43F7A"" />
                            <Setter TargetName=""Track"" Property=""BorderBrush"" Value=""#F43F7A"" />
                            <Setter TargetName=""Knob"" Property=""Fill"" Value=""#FFFFFF"" />
                            <Setter TargetName=""Knob"" Property=""HorizontalAlignment"" Value=""Right"" />
                            <Setter TargetName=""Knob"" Property=""Margin"" Value=""0,0,3,0"" />
                        </Trigger>
                        <Trigger Property=""IsMouseOver"" Value=""True"">
                            <Setter TargetName=""Track"" Property=""BorderBrush"" Value=""#22D3EE"" />
                        </Trigger>
                    </ControlTemplate.Triggers>
                </ControlTemplate>
            </Setter.Value>
        </Setter>
    </Style>

    <!-- Flat matte button -->
    <Style x:Key=""CbtFlatBtn"" TargetType=""Button"">
        <Setter Property=""Background"" Value=""#181820"" />
        <Setter Property=""Foreground"" Value=""#DCE0EE"" />
        <Setter Property=""BorderBrush"" Value=""#2E2E3D"" />
        <Setter Property=""BorderThickness"" Value=""1"" />
        <Setter Property=""FontFamily"" Value=""Bahnschrift"" />
        <Setter Property=""FontSize"" Value=""13"" />
        <Setter Property=""Cursor"" Value=""Hand"" />
        <Setter Property=""Template"">
            <Setter.Value>
                <ControlTemplate TargetType=""Button"">
                    <Border x:Name=""Bd"" Background=""{TemplateBinding Background}""
                            BorderBrush=""{TemplateBinding BorderBrush}""
                            BorderThickness=""{TemplateBinding BorderThickness}""
                            CornerRadius=""4"" Padding=""{TemplateBinding Padding}"">
                        <ContentPresenter HorizontalAlignment=""Center"" VerticalAlignment=""Center"" />
                    </Border>
                    <ControlTemplate.Triggers>
                        <Trigger Property=""IsMouseOver"" Value=""True"">
                            <Setter TargetName=""Bd"" Property=""Background"" Value=""#22222E"" />
                            <Setter TargetName=""Bd"" Property=""BorderBrush"" Value=""#52526B"" />
                            <Setter Property=""Foreground"" Value=""#FFFFFF"" />
                        </Trigger>
                        <Trigger Property=""IsPressed"" Value=""True"">
                            <Setter TargetName=""Bd"" Property=""Background"" Value=""#121218"" />
                        </Trigger>
                    </ControlTemplate.Triggers>
                </ControlTemplate>
            </Setter.Value>
        </Setter>
    </Style>

    <!-- Primary Launch button -->
    <Style x:Key=""CbtLaunchBtn"" TargetType=""Button"">
        <Setter Property=""Background"" Value=""#E83B74"" />
        <Setter Property=""Foreground"" Value=""#FFFFFF"" />
        <Setter Property=""FontFamily"" Value=""Bahnschrift"" />
        <Setter Property=""FontSize"" Value=""15"" />
        <Setter Property=""FontWeight"" Value=""Bold"" />
        <Setter Property=""Cursor"" Value=""Hand"" />
        <Setter Property=""Template"">
            <Setter.Value>
                <ControlTemplate TargetType=""Button"">
                    <Border x:Name=""Bd"" Background=""{TemplateBinding Background}"" CornerRadius=""4"">
                        <ContentPresenter HorizontalAlignment=""Center"" VerticalAlignment=""Center"" />
                    </Border>
                    <ControlTemplate.Triggers>
                        <Trigger Property=""IsMouseOver"" Value=""True"">
                            <Setter TargetName=""Bd"" Property=""Background"" Value=""#FF4F89"" />
                        </Trigger>
                        <Trigger Property=""IsPressed"" Value=""True"">
                            <Setter TargetName=""Bd"" Property=""Background"" Value=""#C72D60"" />
                        </Trigger>
                        <Trigger Property=""IsEnabled"" Value=""False"">
                            <Setter TargetName=""Bd"" Property=""Background"" Value=""#323242"" />
                            <Setter Property=""Foreground"" Value=""#8E93A8"" />
                        </Trigger>
                    </ControlTemplate.Triggers>
                </ControlTemplate>
            </Setter.Value>
        </Setter>
    </Style>

    <!-- Dark TextBox -->
    <Style TargetType=""TextBox"">
        <Setter Property=""Background"" Value=""#181820"" />
        <Setter Property=""Foreground"" Value=""#F2F4FA"" />
        <Setter Property=""CaretBrush"" Value=""#22D3EE"" />
        <Setter Property=""SelectionBrush"" Value=""#F43F7A"" />
        <Setter Property=""BorderBrush"" Value=""#2E2E3D"" />
        <Setter Property=""BorderThickness"" Value=""1"" />
        <Setter Property=""FontFamily"" Value=""Consolas"" />
        <Setter Property=""FontSize"" Value=""12"" />
        <Setter Property=""Height"" Value=""34"" />
        <Setter Property=""Padding"" Value=""10,0,10,0"" />
        <Setter Property=""VerticalContentAlignment"" Value=""Center"" />
        <Setter Property=""Template"">
            <Setter.Value>
                <ControlTemplate TargetType=""TextBox"">
                    <Border x:Name=""Bd"" Background=""{TemplateBinding Background}""
                            BorderBrush=""{TemplateBinding BorderBrush}""
                            BorderThickness=""{TemplateBinding BorderThickness}""
                            CornerRadius=""4"">
                        <ScrollViewer x:Name=""PART_ContentHost"" VerticalAlignment=""Center"" />
                    </Border>
                    <ControlTemplate.Triggers>
                        <Trigger Property=""IsKeyboardFocused"" Value=""True"">
                            <Setter TargetName=""Bd"" Property=""BorderBrush"" Value=""#22D3EE"" />
                        </Trigger>
                    </ControlTemplate.Triggers>
                </ControlTemplate>
            </Setter.Value>
        </Setter>
    </Style>
</ResourceDictionary>";

        [STAThread]
        public static void Main()
        {
            var app = new Application();
            app.Resources = (ResourceDictionary)XamlReader.Parse(ThemeXaml);
            var win = new MainWindow();
            app.Run(win);
        }
    }

    public sealed class MainWindow : Window
    {
        private static readonly Color BgShell = Color.FromRgb(13, 13, 18);
        private static readonly Color BgCanvas = Color.FromRgb(17, 17, 23);
        private static readonly Color Hairline = Color.FromRgb(34, 34, 46);
        private static readonly Color CoralPink = Color.FromRgb(244, 63, 122);
        private static readonly Color Violet = Color.FromRgb(139, 92, 246);
        private static readonly Color Sunset = Color.FromRgb(251, 113, 60);
        private static readonly Color Cyan = Color.FromRgb(34, 211, 238);
        private static readonly Color TextPrimary = Color.FromRgb(244, 245, 250);
        private static readonly Color TextMuted = Color.FromRgb(148, 152, 172);

        private readonly string _baseDir;
        private readonly string _configPath;
        private readonly DiscordRpcClient _discord = new DiscordRpcClient();
        private LauncherConfig _cfg;
        private Process _runningProc;

        private readonly List<Button> _navButtons = new List<Button>();
        private readonly List<UIElement> _pages = new List<UIElement>();
        private TextBlock _pageTitle;
        private TextBlock _pageSubtitle;

        private ComboBox _cbConsole;
        private ComboBox _cbRes;
        private ComboBox _cbUpscaler;
        private ComboBox _cbFrameGen;
        private ComboBox _cbFgBackend;
        private ComboBox _cbFpsCap;
        private ComboBox _cbInputMode;

        private ToggleButton _tgSkipIntro;
        private ToggleButton _tgDynamicVram;
        private ToggleButton _tgAntiLag2;
        private ToggleButton _tgPerfOverlay;
        private ToggleButton _tgHideConsole;
        private ToggleButton _tgHardwareRt;

        private TextBox _tbGameExe;
        private TextBox _tbCacheDir;
        private TextBox _tbDataDir;

        private ToggleButton _tgDiscordEnabled;
        private TextBox _tbDiscordAppId;
        private TextBox _tbDiscordDetails;
        private TextBox _tbDiscordImage;

        private Button _btnPlay;
        private TextBlock _lblStatus;
        private Ellipse _statusDot;
        private TextBlock _lblStateWord;

        public MainWindow()
        {
            _baseDir = AppDomain.CurrentDomain.BaseDirectory;
            _configPath = System.IO.Path.Combine(_baseDir, "cbt-launcher.json");
            _cfg = LoadConfig();

            Title = "Choc0's Big Theft " + LauncherConfig.AppVersion;
            Width = 820;
            Height = 560;
            WindowStartupLocation = WindowStartupLocation.CenterScreen;
            WindowStyle = WindowStyle.None;
            AllowsTransparency = true;
            Background = Brushes.Transparent;
            ResizeMode = ResizeMode.NoResize;
            FontFamily = new FontFamily("Bahnschrift");
            TextOptions.SetTextFormattingMode(this, TextFormattingMode.Display);

            Content = BuildRoot();
            ApplyConfigToUi();
            SwitchTab(0);
#if CBT_VENDOR_NVIDIA_4090
            UpdateStatus("Ready — 7950X + RTX 4090 Edition • Tip: click 'NV Heap 2GB' once before first launch", false);
#elif CBT_VENDOR_NVIDIA
            UpdateStatus("Ready — NVIDIA Edition • Tip: click 'NV Heap 2GB' once to prevent interior crashes", false);
#elif CBT_VENDOR_AMD
            UpdateStatus("Ready — AMD FSR 4 / 3.1 + Anti-Lag 2 • Select game_scarlett_master.exe if first run", false);
#else
            UpdateStatus("Ready — Series X 1440p", false);
#endif
        }

        private UIElement BuildRoot()
        {
            var outer = new Border
            {
                Background = new SolidColorBrush(BgCanvas),
                CornerRadius = new CornerRadius(8),
                BorderThickness = new Thickness(1),
                BorderBrush = new SolidColorBrush(Color.FromRgb(42, 42, 56)),
                Margin = new Thickness(10),
                ClipToBounds = true,
                Effect = new DropShadowEffect { BlurRadius = 20, ShadowDepth = 0, Opacity = 0.65, Color = Colors.Black }
            };

            var shell = new Grid();
            shell.RowDefinitions.Add(new RowDefinition { Height = new GridLength(3) });
            shell.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });

            // Subtle 3px Miami sunset accent bar along the very top edge
            var accent = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(1, 0) };
            accent.GradientStops.Add(new GradientStop(CoralPink, 0.0));
            accent.GradientStops.Add(new GradientStop(Violet, 0.52));
            accent.GradientStops.Add(new GradientStop(Sunset, 1.0));
            var topBar = new Rectangle { Fill = accent };
            Grid.SetRow(topBar, 0);
            shell.Children.Add(topBar);

            // 2-Column Sidebar + Main Content
            var cols = new Grid();
            cols.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(218) });
            cols.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1) });
            cols.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

            var sidebar = BuildSidebar();
            Grid.SetColumn(sidebar, 0);
            cols.Children.Add(sidebar);

            var vline = new Rectangle { Fill = new SolidColorBrush(Hairline) };
            Grid.SetColumn(vline, 1);
            cols.Children.Add(vline);

            var main = BuildMainPanel();
            Grid.SetColumn(main, 2);
            cols.Children.Add(main);

            Grid.SetRow(cols, 1);
            shell.Children.Add(cols);

            outer.Child = shell;
            return outer;
        }

        private UIElement BuildSidebar()
        {
            var side = new Border
            {
                Background = new SolidColorBrush(BgShell),
                Padding = new Thickness(18, 22, 18, 18)
            };
            side.MouseLeftButtonDown += (s, e) =>
            {
                if (e.ButtonState == MouseButtonState.Pressed) DragMove();
            };

            var grid = new Grid();
            grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(28) });
            grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
            grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

            // Wordmark
            var brand = new StackPanel();
            brand.Children.Add(new TextBlock
            {
                Text = "CHOC0'S",
                FontSize = 23,
                FontWeight = FontWeights.Bold,
                Foreground = new SolidColorBrush(TextPrimary),
                LineHeight = 23
            });
            brand.Children.Add(new TextBlock
            {
                Text = "BIG THEFT",
                FontSize = 23,
                FontWeight = FontWeights.Bold,
                Foreground = new SolidColorBrush(CoralPink),
                LineHeight = 23
            });
            brand.Children.Add(new TextBlock
            {
#if CBT_VENDOR_AMD
                Text = "CBT " + LauncherConfig.AppVersion + "  •  AMD EDITION",
#elif CBT_VENDOR_NVIDIA_4090
                Text = "CBT " + LauncherConfig.AppVersion + "  •  7950X + 4090 EDITION",
#elif CBT_VENDOR_NVIDIA
                Text = "CBT " + LauncherConfig.AppVersion + "  •  NVIDIA EDITION",
#else
                Text = "CBT " + LauncherConfig.AppVersion + "  •  BY CHOC0",
#endif
                FontFamily = new FontFamily("Consolas"),
                FontSize = 10.5,
                Foreground = new SolidColorBrush(TextMuted),
                Margin = new Thickness(0, 6, 0, 0)
            });
            Grid.SetRow(brand, 0);
            grid.Children.Add(brand);

            // Navigation items (Director Mode style active row)
            var nav = new StackPanel();
            nav.Children.Add(MakeNavButton("Display & Upscaling", 0));
            nav.Children.Add(MakeNavButton("Performance & Engine", 1));
            nav.Children.Add(MakeNavButton("Game & Cache Paths", 2));
            nav.Children.Add(MakeNavButton("Discord Rich Presence", 3));
            Grid.SetRow(nav, 2);
            grid.Children.Add(nav);

            // Bottom status + keybinds
            var foot = new StackPanel();
            foot.Children.Add(new Rectangle { Height = 1, Fill = new SolidColorBrush(Hairline), Margin = new Thickness(0, 0, 0, 14) });

            var statusRow = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 0, 0, 10) };
            _statusDot = new Ellipse
            {
                Width = 8,
                Height = 8,
                Fill = new SolidColorBrush(Cyan),
                VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(0, 0, 8, 0)
            };
            _lblStateWord = new TextBlock
            {
                Text = "READY",
                FontFamily = new FontFamily("Consolas"),
                FontSize = 11,
                FontWeight = FontWeights.Bold,
                Foreground = new SolidColorBrush(Cyan),
                VerticalAlignment = VerticalAlignment.Center
            };
            statusRow.Children.Add(_statusDot);
            statusRow.Children.Add(_lblStateWord);
            foot.Children.Add(statusRow);

            foot.Children.Add(MakeKeybindLine("F4 / LB+RB+Y", "Director Mode"));
            foot.Children.Add(MakeKeybindLine("F1 / F10", "In-Game Settings"));
            foot.Children.Add(MakeKeybindLine("F3", "Perf Overlay"));

            Grid.SetRow(foot, 3);
            grid.Children.Add(foot);

            side.Child = grid;
            return side;
        }

        private UIElement MakeKeybindLine(string key, string desc)
        {
            var row = new Grid { Margin = new Thickness(0, 0, 0, 4) };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(96) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

            var k = new TextBlock
            {
                Text = key,
                FontFamily = new FontFamily("Consolas"),
                FontSize = 10.5,
                Foreground = new SolidColorBrush(Color.FromRgb(210, 214, 230))
            };
            var d = new TextBlock
            {
                Text = desc,
                FontSize = 11,
                Foreground = new SolidColorBrush(TextMuted)
            };
            Grid.SetColumn(k, 0);
            Grid.SetColumn(d, 1);
            row.Children.Add(k);
            row.Children.Add(d);
            return row;
        }

        private Button MakeNavButton(string label, int index)
        {
            var btn = new Button
            {
                Content = label,
                Height = 38,
                Margin = new Thickness(0, 0, 0, 6),
                Cursor = Cursors.Hand,
                FontFamily = new FontFamily("Bahnschrift"),
                FontSize = 13.5,
                HorizontalContentAlignment = HorizontalAlignment.Left,
                Tag = index
            };
            btn.Click += (s, e) => SwitchTab(index);
            _navButtons.Add(btn);
            return btn;
        }

        private void StyleNavButton(Button btn, bool active)
        {
            var tpl = new ControlTemplate(typeof(Button));
            var grid = new FrameworkElementFactory(typeof(Grid));
            var bg = new FrameworkElementFactory(typeof(Border));
            bg.SetValue(Border.CornerRadiusProperty, new CornerRadius(4));
            bg.SetValue(Border.BackgroundProperty, new SolidColorBrush(active ? Color.FromRgb(245, 246, 250) : Colors.Transparent));
            grid.AppendChild(bg);

            if (active)
            {
                var edgeGrad = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
                edgeGrad.GradientStops.Add(new GradientStop(CoralPink, 0.0));
                edgeGrad.GradientStops.Add(new GradientStop(Cyan, 1.0));
                var edge = new FrameworkElementFactory(typeof(Border));
                edge.SetValue(FrameworkElement.WidthProperty, 3.0);
                edge.SetValue(FrameworkElement.HorizontalAlignmentProperty, HorizontalAlignment.Left);
                edge.SetValue(Border.CornerRadiusProperty, new CornerRadius(4, 0, 0, 4));
                edge.SetValue(Border.BackgroundProperty, edgeGrad);
                grid.AppendChild(edge);
            }

            var text = new FrameworkElementFactory(typeof(ContentPresenter));
            text.SetValue(FrameworkElement.MarginProperty, new Thickness(12, 0, 8, 0));
            text.SetValue(FrameworkElement.VerticalAlignmentProperty, VerticalAlignment.Center);
            grid.AppendChild(text);

            tpl.VisualTree = grid;
            btn.Template = tpl;
            btn.Foreground = new SolidColorBrush(active ? Color.FromRgb(13, 13, 18) : TextMuted);
            btn.FontWeight = active ? FontWeights.Bold : FontWeights.Normal;
        }

        private UIElement BuildMainPanel()
        {
            var grid = new Grid();
            grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(68) });
            grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1) });
            grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
            grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1) });
            grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(74) });

            // Top bar (draggable + page heading + window controls)
            var top = new Border { Padding = new Thickness(28, 14, 18, 10), Background = Brushes.Transparent };
            top.MouseLeftButtonDown += (s, e) =>
            {
                if (e.ButtonState == MouseButtonState.Pressed) DragMove();
            };

            var topGrid = new Grid();
            topGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            topGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            var titleStack = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            _pageTitle = new TextBlock
            {
                Text = "Display & Upscaling",
                FontSize = 18,
                FontWeight = FontWeights.Bold,
                Foreground = new SolidColorBrush(TextPrimary)
            };
            _pageSubtitle = new TextBlock
            {
                Text = "Resolution, FSR / DLSS quality, and frame generation",
                FontSize = 12,
                Foreground = new SolidColorBrush(TextMuted),
                Margin = new Thickness(0, 2, 0, 0)
            };
            titleStack.Children.Add(_pageTitle);
            titleStack.Children.Add(_pageSubtitle);
            Grid.SetColumn(titleStack, 0);
            topGrid.Children.Add(titleStack);

            var winBtns = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Top };
            var btnMin = MakeCaptionBtn("—", (s, e) => WindowState = WindowState.Minimized);
            var btnClose = MakeCaptionBtn("✕", (s, e) => { _discord.Dispose(); SaveConfigFromUi(); Close(); });
            winBtns.Children.Add(btnMin);
            winBtns.Children.Add(btnClose);
            Grid.SetColumn(winBtns, 1);
            topGrid.Children.Add(winBtns);

            top.Child = topGrid;
            Grid.SetRow(top, 0);
            grid.Children.Add(top);

            var h1 = new Rectangle { Fill = new SolidColorBrush(Hairline) };
            Grid.SetRow(h1, 1);
            grid.Children.Add(h1);

            // Pages container
            var contentHost = new Grid { Margin = new Thickness(28, 18, 28, 16) };
            var pDisplay = BuildDisplayPage();
            var pPerf = BuildPerformancePage();
            var pPaths = BuildPathsPage();
            var pDiscord = BuildDiscordPage();
            _pages.Add(pDisplay);
            _pages.Add(pPerf);
            _pages.Add(pPaths);
            _pages.Add(pDiscord);
            foreach (var p in _pages) contentHost.Children.Add(p);

            Grid.SetRow(contentHost, 2);
            grid.Children.Add(contentHost);

            var h2 = new Rectangle { Fill = new SolidColorBrush(Hairline) };
            Grid.SetRow(h2, 3);
            grid.Children.Add(h2);

            // Footer bar
            var footer = new Border { Background = new SolidColorBrush(BgShell), Padding = new Thickness(28, 14, 24, 14) };
            var fGrid = new Grid();
            fGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            fGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            _lblStatus = new TextBlock
            {
                Text = "Ready",
                FontSize = 12.5,
                Foreground = new SolidColorBrush(TextMuted),
                VerticalAlignment = VerticalAlignment.Center,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            Grid.SetColumn(_lblStatus, 0);
            fGrid.Children.Add(_lblStatus);

            var actions = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
#if CBT_VENDOR_NVIDIA || CBT_VENDOR_NVIDIA_4090
            var btnNvHeap = new Button { Content = "NV Heap 2GB", Height = 38, Padding = new Thickness(12, 0, 12, 0), Margin = new Thickness(0, 0, 8, 0), Style = (Style)Application.Current.Resources["CbtFlatBtn"] };
            btnNvHeap.Click += OnNvHeapClicked;
            actions.Children.Add(btnNvHeap);
#endif
            var btnLogs = new Button { Content = "Logs", Height = 38, Padding = new Thickness(14, 0, 14, 0), Style = (Style)Application.Current.Resources["CbtFlatBtn"] };
            btnLogs.Click += OnOpenLogs;
            var btnReset = new Button { Content = "Defaults", Height = 38, Padding = new Thickness(14, 0, 14, 0), Margin = new Thickness(8, 0, 0, 0), Style = (Style)Application.Current.Resources["CbtFlatBtn"] };
            btnReset.Click += OnResetDefaults;

            _btnPlay = new Button
            {
                Content = "LAUNCH CBT",
                Width = 152,
                Height = 40,
                Margin = new Thickness(12, 0, 0, 0),
                Style = (Style)Application.Current.Resources["CbtLaunchBtn"]
            };
            _btnPlay.Click += OnPlayClicked;

            actions.Children.Add(btnLogs);
            actions.Children.Add(btnReset);
            actions.Children.Add(_btnPlay);
            Grid.SetColumn(actions, 1);
            fGrid.Children.Add(actions);

            footer.Child = fGrid;
            Grid.SetRow(footer, 4);
            grid.Children.Add(footer);

            return grid;
        }

        private Button MakeCaptionBtn(string glyph, RoutedEventHandler onClick)
        {
            var btn = new Button
            {
                Content = glyph,
                Width = 30,
                Height = 26,
                Margin = new Thickness(4, 0, 0, 0),
                Padding = new Thickness(0),
                Style = (Style)Application.Current.Resources["CbtFlatBtn"]
            };
            btn.Click += onClick;
            return btn;
        }

        private UIElement BuildDisplayPage()
        {
            var stack = new StackPanel();
            _cbConsole = MakeCombo(new[] { "Series X", "Series S" });
            _cbRes = MakeCombo(new[] { "1440p", "1080p", "1080to1440", "4k", "3440x1440", "900p", "720p" });
            _cbUpscaler = MakeCombo(new[] { "balanced", "quality", "ultra-quality", "dlaa", "performance", "ultra-performance", "off" });
            _cbFrameGen = MakeCombo(new[] { "2", "off", "3", "4" });
            _cbFgBackend = MakeCombo(new[] { "fsr", "auto", "dlss", "ditto" });
            _cbFpsCap = MakeCombo(new[] { "default", "30", "40", "60" });

            stack.Children.Add(MakeSettingRow("Console Profile", "Hardware profile exposed to the game", _cbConsole));
            stack.Children.Add(MakeSettingRow("Output Resolution", "Target display resolution", _cbRes));
            stack.Children.Add(MakeSettingRow("Upscaler Quality", "FSR 4 / DLSS internal render scale", _cbUpscaler));
            stack.Children.Add(MakeSettingRow("Frame Generation", "Generated frame multiplier", _cbFrameGen));
            stack.Children.Add(MakeSettingRow("FG Backend", "Frame generation provider (FSR recommended on AMD)", _cbFgBackend));
            stack.Children.Add(MakeSettingRow("FPS Cap", "Base frame rate target before frame generation", _cbFpsCap));
            return stack;
        }

        private UIElement BuildPerformancePage()
        {
            var stack = new StackPanel();
            _cbInputMode = MakeCombo(new[] { "Auto (Pad + M&K)", "Mouse & Keyboard", "Controller" });
            _tgSkipIntro = MakeSwitch();
            _tgDynamicVram = MakeSwitch();
            _tgAntiLag2 = MakeSwitch();
            _tgHardwareRt = MakeSwitch();
            _tgPerfOverlay = MakeSwitch();
            _tgHideConsole = MakeSwitch();

            stack.Children.Add(MakeSettingRow("Input Mode", "Force Mouse & Keyboard (with key prompts) or auto-detect", _cbInputMode));
            stack.Children.Add(MakeSettingRow("Skip Intro Videos", "Jump straight to the title screen on launch", _tgSkipIntro));
            stack.Children.Add(MakeSettingRow("Dynamic VRAM", "Keep VRAM residency smooth while driving", _tgDynamicVram));
            stack.Children.Add(MakeSettingRow("AMD Anti-Lag 2", "Low-latency pacing for RDNA 3 GPUs", _tgAntiLag2));
            stack.Children.Add(MakeSettingRow("Hardware Ray Tracing", "Use GPU hardware ray tracing pipelines", _tgHardwareRt));
            stack.Children.Add(MakeSettingRow("F3 Overlay on Start", "Show performance overlay immediately at boot", _tgPerfOverlay));
            stack.Children.Add(MakeSettingRow("Hide Console Window", "Launch silently without a background console", _tgHideConsole));
            return new ScrollViewer
            {
                Content = stack,
                VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
                HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled
            };
        }

        private UIElement BuildPathsPage()
        {
            var stack = new StackPanel();
            _tbGameExe = new TextBox();
            _tbCacheDir = new TextBox();
            _tbDataDir = new TextBox();

            stack.Children.Add(MakePathBlock("Game Executable", "Path to game_scarlett_master.exe", _tbGameExe, true));
            stack.Children.Add(MakePathBlock("Shader Cache Directory (CBT_CACHE_DIR)", "Warmed PSO pipeline store — kept intact across updates", _tbCacheDir, false));
            stack.Children.Add(MakePathBlock("Save Data Directory (CBT_DATA_DIR)", "Persistent profile & save storage", _tbDataDir, false));
            return stack;
        }

        private UIElement BuildDiscordPage()
        {
            var stack = new StackPanel();
            _tgDiscordEnabled = MakeSwitch();
            _tbDiscordAppId = new TextBox();
            _tbDiscordDetails = new TextBox();
            _tbDiscordImage = new TextBox();

            stack.Children.Add(MakeSettingRow("Enable Rich Presence", "Show live playing status + elapsed time in Discord while CBT runs", _tgDiscordEnabled));

            // Application ID row with Dev Portal button
            var idBlock = new StackPanel { Margin = new Thickness(0, 14, 0, 14) };
            idBlock.Children.Add(new TextBlock
            {
                Text = "Discord Application ID",
                FontSize = 13.5,
                FontWeight = FontWeights.SemiBold,
                Foreground = new SolidColorBrush(TextPrimary)
            });
            idBlock.Children.Add(new TextBlock
            {
                Text = "Create a free app in Discord Developer Portal (its name becomes the game title shown)",
                FontSize = 11.5,
                Foreground = new SolidColorBrush(TextMuted),
                Margin = new Thickness(0, 1, 0, 8)
            });
            var idRow = new Grid();
            idRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            idRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(8) });
            idRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(108) });
            Grid.SetColumn(_tbDiscordAppId, 0);
            idRow.Children.Add(_tbDiscordAppId);
            var btnPortal = new Button { Content = "Dev Portal", Height = 34, Style = (Style)Application.Current.Resources["CbtFlatBtn"] };
            btnPortal.Click += (s, e) =>
            {
                Process.Start(new ProcessStartInfo("https://discord.com/developers/applications") { UseShellExecute = true });
            };
            Grid.SetColumn(btnPortal, 2);
            idRow.Children.Add(btnPortal);
            idBlock.Children.Add(idRow);
            stack.Children.Add(idBlock);

            // Details + Image Key side-by-side
            var split = new Grid { Margin = new Thickness(0, 0, 0, 16) };
            split.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1.4, GridUnitType.Star) });
            split.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(12) });
            split.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

            var detCol = new StackPanel();
            detCol.Children.Add(new TextBlock { Text = "Status Line", FontSize = 12.5, FontWeight = FontWeights.SemiBold, Foreground = new SolidColorBrush(TextPrimary), Margin = new Thickness(0, 0, 0, 5) });
            detCol.Children.Add(_tbDiscordDetails);
            Grid.SetColumn(detCol, 0);
            split.Children.Add(detCol);

            var imgCol = new StackPanel();
            imgCol.Children.Add(new TextBlock { Text = "Cover Art Key (optional)", FontSize = 12.5, FontWeight = FontWeights.SemiBold, Foreground = new SolidColorBrush(TextPrimary), Margin = new Thickness(0, 0, 0, 5) });
            imgCol.Children.Add(_tbDiscordImage);
            Grid.SetColumn(imgCol, 2);
            split.Children.Add(imgCol);
            stack.Children.Add(split);

            var testRow = new StackPanel { Orientation = Orientation.Horizontal };
            var btnTest = new Button { Content = "Test Discord RPC", Height = 34, Padding = new Thickness(14, 0, 14, 0), Style = (Style)Application.Current.Resources["CbtFlatBtn"] };
            btnTest.Click += OnTestDiscordClicked;
            var btnClear = new Button { Content = "Clear Status", Height = 34, Padding = new Thickness(14, 0, 14, 0), Margin = new Thickness(8, 0, 0, 0), Style = (Style)Application.Current.Resources["CbtFlatBtn"] };
            btnClear.Click += (s, e) => { _discord.Clear(); UpdateStatus("Discord Rich Presence cleared", false); };
            testRow.Children.Add(btnTest);
            testRow.Children.Add(btnClear);
            stack.Children.Add(testRow);

            return stack;
        }

        private UIElement MakeSettingRow(string title, string desc, FrameworkElement control)
        {
            var container = new StackPanel();
            var row = new Grid { Height = 52 };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(16) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(195) });

            var text = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            text.Children.Add(new TextBlock
            {
                Text = title,
                FontSize = 13.5,
                FontWeight = FontWeights.SemiBold,
                Foreground = new SolidColorBrush(TextPrimary)
            });
            text.Children.Add(new TextBlock
            {
                Text = desc,
                FontSize = 11.5,
                Foreground = new SolidColorBrush(TextMuted),
                Margin = new Thickness(0, 1, 0, 0)
            });
            Grid.SetColumn(text, 0);
            row.Children.Add(text);

            control.VerticalAlignment = VerticalAlignment.Center;
            if (control is ToggleButton)
                control.HorizontalAlignment = HorizontalAlignment.Right;
            Grid.SetColumn(control, 2);
            row.Children.Add(control);

            container.Children.Add(row);
            container.Children.Add(new Rectangle { Height = 1, Fill = new SolidColorBrush(Color.FromArgb(140, 34, 34, 46)) });
            return container;
        }

        private UIElement MakePathBlock(string title, string desc, TextBox box, bool isFile)
        {
            var stack = new StackPanel { Margin = new Thickness(0, 0, 0, 20) };
            stack.Children.Add(new TextBlock
            {
                Text = title,
                FontSize = 13.5,
                FontWeight = FontWeights.SemiBold,
                Foreground = new SolidColorBrush(TextPrimary)
            });
            stack.Children.Add(new TextBlock
            {
                Text = desc,
                FontSize = 11.5,
                Foreground = new SolidColorBrush(TextMuted),
                Margin = new Thickness(0, 1, 0, 8)
            });

            var row = new Grid();
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(8) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(84) });

            Grid.SetColumn(box, 0);
            row.Children.Add(box);

            var browse = new Button
            {
                Content = "Browse",
                Height = 34,
                Style = (Style)Application.Current.Resources["CbtFlatBtn"]
            };
            browse.Click += (s, e) =>
            {
                if (isFile)
                {
                    var dlg = new OpenFileDialog
                    {
                        Title = "Select Game Executable",
                        Filter = "Executable (*.exe)|*.exe|All Files (*.*)|*.*"
                    };
                    if (File.Exists(box.Text))
                        dlg.InitialDirectory = System.IO.Path.GetDirectoryName(box.Text);
                    if (dlg.ShowDialog(this) == true)
                        box.Text = dlg.FileName;
                }
                else
                {
                    var dlg = new OpenFileDialog
                    {
                        Title = "Select Folder",
                        CheckFileExists = false,
                        CheckPathExists = true,
                        FileName = "Select Folder"
                    };
                    if (Directory.Exists(box.Text))
                        dlg.InitialDirectory = box.Text;
                    if (dlg.ShowDialog(this) == true)
                    {
                        string dir = System.IO.Path.GetDirectoryName(dlg.FileName);
                        if (!string.IsNullOrEmpty(dir)) box.Text = dir;
                    }
                }
            };
            Grid.SetColumn(browse, 2);
            row.Children.Add(browse);

            stack.Children.Add(row);
            return stack;
        }

        private ComboBox MakeCombo(string[] items)
        {
            var cb = new ComboBox();
            foreach (var item in items) cb.Items.Add(item);
            return cb;
        }

        private ToggleButton MakeSwitch()
        {
            return new ToggleButton { Style = (Style)Application.Current.Resources["CbtSwitch"] };
        }

        private void SwitchTab(int index)
        {
            for (int i = 0; i < _pages.Count; i++)
            {
                _pages[i].Visibility = (i == index) ? Visibility.Visible : Visibility.Collapsed;
                StyleNavButton(_navButtons[i], i == index);
            }
            if (index == 0)
            {
                _pageTitle.Text = "Display & Upscaling";
                _pageSubtitle.Text = "Resolution, FSR / DLSS quality, and frame generation";
            }
            else if (index == 1)
            {
                _pageTitle.Text = "Performance & Engine";
                _pageSubtitle.Text = "VRAM management, Anti-Lag 2, ray tracing, and startup behavior";
            }
            else if (index == 2)
            {
                _pageTitle.Text = "Game & Cache Paths";
                _pageSubtitle.Text = "Executable location, warmed PSO cache, and save data";
            }
            else
            {
                _pageTitle.Text = "Discord Rich Presence";
                _pageSubtitle.Text = "Broadcast live playing status & elapsed timer to Discord";
            }
        }

        private void ApplyConfigToUi()
        {
            SelectCombo(_cbConsole, _cfg.ConsoleProfile);
            SelectCombo(_cbRes, _cfg.Resolution);
            SelectCombo(_cbUpscaler, _cfg.UpscalerQuality);
            SelectCombo(_cbFrameGen, _cfg.FrameGen);
            SelectCombo(_cbFgBackend, _cfg.FgBackend);
            SelectCombo(_cbFpsCap, _cfg.FpsCap);
            SelectCombo(_cbInputMode, string.IsNullOrWhiteSpace(_cfg.InputMode) ? "Auto (Pad + M&K)" : _cfg.InputMode);

            _tgSkipIntro.IsChecked = _cfg.SkipIntro;
            _tgDynamicVram.IsChecked = _cfg.DynamicVram;
            _tgAntiLag2.IsChecked = _cfg.AntiLag2;
            _tgPerfOverlay.IsChecked = _cfg.PerfOverlay;
            _tgHideConsole.IsChecked = _cfg.HideConsole;
            _tgHardwareRt.IsChecked = _cfg.HardwareRt;

            _tbGameExe.Text = _cfg.GameExe ?? "";
            _tbCacheDir.Text = _cfg.CacheDir ?? "";
            _tbDataDir.Text = _cfg.DataDir ?? "";

            _tgDiscordEnabled.IsChecked = _cfg.DiscordEnabled;
            _tbDiscordAppId.Text = string.IsNullOrWhiteSpace(_cfg.DiscordAppId)
                ? LauncherConfig.DefaultDiscordAppId
                : _cfg.DiscordAppId;
            _tbDiscordDetails.Text = string.IsNullOrWhiteSpace(_cfg.DiscordDetails) ? "Exploring Leonida" : _cfg.DiscordDetails;
            _tbDiscordImage.Text = string.IsNullOrWhiteSpace(_cfg.DiscordImageKey) ? "cover" : _cfg.DiscordImageKey;
        }

        private static void SelectCombo(ComboBox cb, string value)
        {
            for (int i = 0; i < cb.Items.Count; i++)
            {
                if (string.Equals(cb.Items[i] as string, value, StringComparison.OrdinalIgnoreCase))
                {
                    cb.SelectedIndex = i;
                    return;
                }
            }
            if (cb.Items.Count > 0) cb.SelectedIndex = 0;
        }

        private void ReadUiToConfig()
        {
            _cfg.ConsoleProfile = (_cbConsole.SelectedItem as string) ?? "Series X";
            _cfg.Resolution = (_cbRes.SelectedItem as string) ?? "1440p";
            _cfg.UpscalerQuality = (_cbUpscaler.SelectedItem as string) ?? "balanced";
            _cfg.FrameGen = (_cbFrameGen.SelectedItem as string) ?? "2";
            _cfg.FgBackend = (_cbFgBackend.SelectedItem as string) ?? "fsr";
            _cfg.FpsCap = (_cbFpsCap.SelectedItem as string) ?? "default";
            _cfg.InputMode = (_cbInputMode.SelectedItem as string) ?? "Auto (Pad + M&K)";

            _cfg.SkipIntro = _tgSkipIntro.IsChecked == true;
            _cfg.DynamicVram = _tgDynamicVram.IsChecked == true;
            _cfg.AntiLag2 = _tgAntiLag2.IsChecked == true;
            _cfg.PerfOverlay = _tgPerfOverlay.IsChecked == true;
            _cfg.HideConsole = _tgHideConsole.IsChecked == true;
            _cfg.HardwareRt = _tgHardwareRt.IsChecked == true;

            _cfg.GameExe = (_tbGameExe.Text ?? "").Trim();
            _cfg.CacheDir = (_tbCacheDir.Text ?? "").Trim();
            _cfg.DataDir = (_tbDataDir.Text ?? "").Trim();

            _cfg.DiscordEnabled = _tgDiscordEnabled.IsChecked == true;
            _cfg.DiscordAppId = (_tbDiscordAppId.Text ?? "").Trim();
            _cfg.DiscordDetails = (_tbDiscordDetails.Text ?? "").Trim();
            _cfg.DiscordImageKey = (_tbDiscordImage.Text ?? "").Trim();
        }

        private LauncherConfig LoadConfig()
        {
            try
            {
                if (File.Exists(_configPath))
                {
                    using (var fs = File.OpenRead(_configPath))
                    {
                        var ser = new DataContractJsonSerializer(typeof(LauncherConfig));
                        var loaded = ser.ReadObject(fs) as LauncherConfig;
                        if (loaded != null)
                        {
                            string localApp = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
                            if (IsForeignUserPath(loaded.CacheDir))
                                loaded.CacheDir = System.IO.Path.Combine(localApp, "cbt", "cache");
                            if (IsForeignUserPath(loaded.DataDir))
                                loaded.DataDir = System.IO.Path.Combine(localApp, "cbt", "data");
                            if (string.IsNullOrWhiteSpace(loaded.DiscordAppId))
                            {
                                loaded.DiscordAppId = LauncherConfig.DefaultDiscordAppId;
                                loaded.DiscordEnabled = true;
                            }
                            return loaded;
                        }
                    }
                }
            }
            catch { }
            return LauncherConfig.CreateDefaults();
        }

        private static bool IsForeignUserPath(string path)
        {
            if (string.IsNullOrWhiteSpace(path)) return true;
            string p = path.Trim();
            int idx = p.IndexOf(@"\Users\", StringComparison.OrdinalIgnoreCase);
            if (idx >= 0)
            {
                int start = idx + 7;
                int end = p.IndexOf('\\', start);
                string profileRoot = (end > start) ? p.Substring(0, end) : p;
                if (!Directory.Exists(profileRoot)) return true;
            }
            return false;
        }

        private void SaveConfigFromUi()
        {
            try
            {
                ReadUiToConfig();
                using (var fs = File.Create(_configPath))
                {
                    var ser = new DataContractJsonSerializer(typeof(LauncherConfig));
                    ser.WriteObject(fs, _cfg);
                }
            }
            catch { }
        }

        private void OnResetDefaults(object sender, RoutedEventArgs e)
        {
            _cfg = LauncherConfig.CreateDefaults();
            ApplyConfigToUi();
            SaveConfigFromUi();
#if CBT_VENDOR_NVIDIA_4090
            UpdateStatus("Reset to 7950X + RTX 4090 defaults (Series X • DLSS Quality • FG 2x • Reflex Boost)", false);
#elif CBT_VENDOR_NVIDIA
            UpdateStatus("Reset to Series X 1440p • NVIDIA DLSS defaults", false);
#else
            UpdateStatus("Reset to Series X 1440p • FSR 4 defaults", false);
#endif
        }

        private void OnOpenLogs(object sender, RoutedEventArgs e)
        {
            string logDir = System.IO.Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "cbt", "logs");
            Directory.CreateDirectory(logDir);
            Process.Start(new ProcessStartInfo("explorer.exe", "\"" + logDir + "\"") { UseShellExecute = true });
        }

        private void OnTestDiscordClicked(object sender, RoutedEventArgs e)
        {
            SaveConfigFromUi();
            string appId = _cfg.DiscordAppId;
            string details = _cfg.DiscordDetails;
            string state = _cfg.ConsoleProfile + " • " + _cfg.Resolution + " • CBT";
            string img = _cfg.DiscordImageKey;
            int pid = Process.GetCurrentProcess().Id;
            UpdateStatus("Connecting to Discord...", false);
            Task.Run(() =>
            {
                string err;
                bool ok = _discord.ConnectAndSet(appId, pid, details, state, img, out err);
                Dispatcher.Invoke(() =>
                {
                    if (ok)
                        UpdateStatus("Discord Rich Presence connected! Check your Discord profile", false);
                    else
                        UpdateStatus("Discord RPC: " + (err ?? "connection failed"), true);
                });
            });
        }

#if CBT_VENDOR_NVIDIA || CBT_VENDOR_NVIDIA_4090
        private void OnNvHeapClicked(object sender, RoutedEventArgs e)
        {
            string cbtExe = System.IO.Path.Combine(_baseDir, "CBT.exe");
            if (!File.Exists(cbtExe))
            {
                UpdateStatus("CBT.exe not found beside CBT-Launcher.exe", true);
                return;
            }
            try
            {
                Process.Start(new ProcessStartInfo
                {
                    FileName = cbtExe,
                    Arguments = "nv-profile --mb 2048",
                    WorkingDirectory = _baseDir,
                    UseShellExecute = true,
                    Verb = "runas"
                });
                UpdateStatus("Requested NVIDIA 2048 MiB shader heap profile (Admin)", false);
            }
            catch (Exception ex)
            {
                UpdateStatus("NV Heap canceled: " + ex.Message, true);
            }
        }
#endif

        private void OnPlayClicked(object sender, RoutedEventArgs e)
        {
            if (_runningProc != null && !_runningProc.HasExited)
            {
                UpdateStatus("CBT.exe is already running", true);
                return;
            }

            SaveConfigFromUi();

            string cbtExe = System.IO.Path.Combine(_baseDir, "CBT.exe");
            if (!File.Exists(cbtExe))
            {
                UpdateStatus("CBT.exe not found beside CBT-Launcher.exe", true);
                return;
            }
            if (string.IsNullOrWhiteSpace(_cfg.GameExe) || !File.Exists(_cfg.GameExe))
            {
                UpdateStatus("Game executable not found — check Game & Cache Paths", true);
                SwitchTab(2);
                return;
            }

            var args = new List<string>();
            args.Add("play");
            args.Add("\"" + _cfg.GameExe + "\"");
            if (string.Equals(_cfg.ConsoleProfile, "Series S", StringComparison.OrdinalIgnoreCase))
                args.Add("--series-s");
            if (!string.IsNullOrWhiteSpace(_cfg.Resolution))
            {
                args.Add("--res");
                args.Add(_cfg.Resolution);
            }
            if (!string.IsNullOrWhiteSpace(_cfg.UpscalerQuality))
            {
                args.Add("--dlss");
                args.Add(_cfg.UpscalerQuality);
            }
            if (!string.IsNullOrWhiteSpace(_cfg.FgBackend))
            {
                args.Add("--fg-type");
                args.Add(_cfg.FgBackend);
            }
            if (!string.IsNullOrWhiteSpace(_cfg.FrameGen))
            {
                args.Add("--framegen");
                args.Add(_cfg.FrameGen);
            }
            if (!string.IsNullOrWhiteSpace(_cfg.FpsCap) &&
                !string.Equals(_cfg.FpsCap, "default", StringComparison.OrdinalIgnoreCase))
            {
                args.Add("--fps");
                args.Add(_cfg.FpsCap);
            }

            var psi = new ProcessStartInfo
            {
                FileName = cbtExe,
                Arguments = string.Join(" ", args),
                WorkingDirectory = _baseDir,
                UseShellExecute = false,
                RedirectStandardOutput = false,
                RedirectStandardError = false,
                RedirectStandardInput = false,
                CreateNoWindow = _cfg.HideConsole
            };

            if (!string.IsNullOrWhiteSpace(_cfg.DataDir))
                psi.EnvironmentVariables["CBT_DATA_DIR"] = _cfg.DataDir;
            if (!string.IsNullOrWhiteSpace(_cfg.CacheDir))
                psi.EnvironmentVariables["CBT_CACHE_DIR"] = _cfg.CacheDir;

            string dlssDir = System.IO.Path.Combine(_baseDir, "dlss");
            if (Directory.Exists(dlssDir))
            {
                psi.EnvironmentVariables["LARP_DLSS_PATH"] = dlssDir;
                psi.EnvironmentVariables["LARP_STREAMLINE_DIR"] = dlssDir;
            }

            psi.EnvironmentVariables["CBT_SKIP_INTRO"] = _cfg.SkipIntro ? "1" : "0";
            psi.EnvironmentVariables["CBT_DYNAMIC_VRAM"] = _cfg.DynamicVram ? "1" : "0";
            psi.EnvironmentVariables["CBT_ANTILAG2"] = _cfg.AntiLag2 ? "1" : "0";
            psi.EnvironmentVariables["CBT_HW_RT"] = _cfg.HardwareRt ? "1" : "0";
            psi.EnvironmentVariables["CBT_PERF_OVERLAY"] = _cfg.PerfOverlay ? "1" : "0";
            psi.EnvironmentVariables["CBT_NO_CONSOLE"] = _cfg.HideConsole ? "1" : "0";

#if CBT_VENDOR_NVIDIA_4090
            // Behind-the-scenes zero-quality-loss tuning for Ryzen 9 7950X (16C/32T) + 64 GB DDR5 + RTX 4090 (24 GB VRAM)
            psi.EnvironmentVariables["LARP_DSTORAGE_WORKERS"] = "12";
            psi.EnvironmentVariables["LARP_DSTORAGE_STAGING_MB"] = "256";
            psi.EnvironmentVariables["LARP_PRELOAD_THREADS"] = "16";
            psi.EnvironmentVariables["LARP_STREAM_BUDGET"] = "0";
            psi.EnvironmentVariables["LARP_KEPT_MIPS_MB"] = "2048";
            psi.EnvironmentVariables["LARP_ALIAS_SHARE"] = "0";
            psi.EnvironmentVariables["LARP_LIST_KEEP_KB"] = "256";
            psi.EnvironmentVariables["LARP_DRIVER_CACHE_TRIM"] = "0";
            psi.EnvironmentVariables["LARP_REFLEX"] = "boost";
            psi.EnvironmentVariables["LARP_WAIT_SPIN_US"] = "50";
            psi.EnvironmentVariables["LARP_APU_THREADS"] = "6";
            psi.EnvironmentVariables["LARP_DSP_THREADS"] = "4";
#endif

            if (string.Equals(_cfg.InputMode, "Mouse & Keyboard", StringComparison.OrdinalIgnoreCase))
            {
                psi.EnvironmentVariables["CBT_MNK"] = "1";
                psi.EnvironmentVariables["CBT_CONTROLS"] = "mnk";
                psi.EnvironmentVariables["CBT_PROMPTS"] = "keys";
            }
            else if (string.Equals(_cfg.InputMode, "Controller", StringComparison.OrdinalIgnoreCase))
            {
                psi.EnvironmentVariables["CBT_CONTROLS"] = "pad";
            }

            try
            {
                _runningProc = Process.Start(psi);
                if (_runningProc == null)
                {
                    UpdateStatus("Failed to start CBT.exe", true);
                    return;
                }

                _btnPlay.IsEnabled = false;
                _btnPlay.Content = "RUNNING";
                _lblStateWord.Text = "RUNNING";
                _lblStateWord.Foreground = new SolidColorBrush(CoralPink);
                _statusDot.Fill = new SolidColorBrush(CoralPink);
                UpdateStatus("Running " + _cfg.ConsoleProfile + " " + _cfg.Resolution + " • " + _cfg.FgBackend.ToUpperInvariant() + " FG " + _cfg.FrameGen, false);

                var proc = _runningProc;
                if (_cfg.DiscordEnabled && !string.IsNullOrWhiteSpace(_cfg.DiscordAppId))
                {
                    string appId = _cfg.DiscordAppId;
                    string details = _cfg.DiscordDetails;
                    string state = _cfg.ConsoleProfile + " • " + _cfg.Resolution + " • " + _cfg.FgBackend.ToUpperInvariant() + " FG " + _cfg.FrameGen;
                    string img = _cfg.DiscordImageKey;
                    int gamePid = proc.Id;
                    Task.Run(() =>
                    {
                        string err;
                        _discord.ConnectAndSet(appId, gamePid, details, state, img, out err);
                    });
                }

                Task.Run(() =>
                {
                    proc.WaitForExit();
                    int code = proc.ExitCode;
                    _discord.Clear();
                    Dispatcher.Invoke(() =>
                    {
                        _btnPlay.IsEnabled = true;
                        _btnPlay.Content = "LAUNCH CBT";
                        _lblStateWord.Text = "READY";
                        _lblStateWord.Foreground = new SolidColorBrush(Cyan);
                        _statusDot.Fill = new SolidColorBrush(Cyan);
                        if (code == 0)
                            UpdateStatus("Session ended cleanly", false);
                        else
                            UpdateStatus("Exited with code " + code + " — open Logs to inspect", true);
                    });
                });
            }
            catch (Exception ex)
            {
                UpdateStatus("Launch error: " + ex.Message, true);
            }
        }

        private void UpdateStatus(string msg, bool isError)
        {
            _lblStatus.Text = msg;
            _lblStatus.Foreground = new SolidColorBrush(isError ? CoralPink : TextMuted);
        }
    }
}
