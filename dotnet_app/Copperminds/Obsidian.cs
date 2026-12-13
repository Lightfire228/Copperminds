
using System.Diagnostics;
using System.Runtime.InteropServices;
using Serilog;

namespace Copperminds;



public static class Obsidian {

    // TODO: config
    public const string VAULT_NAME      = "Notes_dev"; 
    public const int    DEBOUNCE_MILLIS = 100;

    private static readonly Debounce debounce = new();

    public static void OpenFile(string filename) {

        debounce.Run(async () => {
            var file  = filename;
            var vault = VAULT_NAME;


            var p = Process.Start(new ProcessStartInfo("obsidian", ["open", $"file={file}", $"vault={vault}"]) {
                RedirectStandardError  = true,
                RedirectStandardOutput = true,
            }) 
                ?? throw new Exception("Unable to call obsidian cli")
            ;

            var err = p.StandardOutput.ReadToEnd() ?? "";
            if (err.Contains("Error")) {
                throw new Exception(err);
            }

            #if Windows 
                SetForegroundWindow(handle);
            #endif


        });
    }

    #if Windows
        private static readonly IntPtr handle = GetWindow();

        [DllImport("user32.dll")]
        private static extern bool SetForegroundWindow(IntPtr hWind);

        [DllImport("user32.dll", SetLastError = true)]
        private static extern IntPtr FindWindowA(string? lpClassName, string lpWindowName);

        // this is unbelievably stupid
        // https://learn.microsoft.com/en-us/troubleshoot/windows-server/performance/obtain-console-window-handle
        static IntPtr GetWindow() {
            Debug.Assert(OperatingSystem.IsWindows());

            var oldTitle = Console.Title;

            var title = new Guid().ToString();

            Console.Title = title;
            Thread.Sleep(40);

            var ptr = FindWindowA(null, title);
            Console.Title = oldTitle;

            if (ptr == 0) {
                throw new Exception("Unable to get window handle");
            }

            return ptr;
        }

    #endif
}

public class Debounce {
    public int Millis { get; set; } = Obsidian.DEBOUNCE_MILLIS;

    private CancellationTokenSource source = new();
    private DateTime                last   = DateTime.Now;

    public void Run(Func<Task> func) {

        Log.Debug("now: {now} - last {last}", DateTime.Now, last);

        if ( (DateTime.Now - last).Milliseconds < Millis) {
            source.Cancel();
            source = new();
        }

        last   = DateTime.Now;
        var ct = source.Token;

        Task.Run(async () => {
            await Task.Delay(Millis);

            if (ct.IsCancellationRequested) {
                Log.Debug("Debounce cancelled");
                return;
            }

            await func();
        });
    }
}
