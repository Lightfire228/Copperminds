
using System.Data;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using Copperminds;
using Copperminds.Cli;
using Copperminds.VaultIndex;
using Markdig.Extensions.Tables;
using Microsoft.Extensions.Logging;
using Microsoft.VisualBasic.FileIO;
using Serilog;
using Terminal.Gui.App;
using Terminal.Gui.Drivers;
using Terminal.Gui.Input;
using Terminal.Gui.ViewBase;
using Terminal.Gui.Views;

namespace Copperminds;

public class Program {

    public static void Main(string[] args) {
        
        InitLogger();
        Vault vault = BuildVault();

        using var watcher = InitFileWatch(vault.VaultPath);

        var ui = BuildUi(vault, watcher);
        
        using var app    = ui.Item1;
        using var window = ui.Item2;

        try {
            app.Run(window);
        }
        catch(Exception e) {
            Log.Error(e, "Uncaught error");
        }

    }

    static FileSystemWatcher InitFileWatch(string path) =>
        new FileSystemWatcher(path) {
            Filter                = "*.md",
            IncludeSubdirectories = true,
            EnableRaisingEvents   = true,
            NotifyFilter          = 
                  NotifyFilters.FileName
                | NotifyFilters.CreationTime
                | NotifyFilters.Attributes
                | NotifyFilters.Size
                | NotifyFilters.LastWrite
        } 
            ?? throw new Exception("could not create file watcher")
    ;

    static void InitLogger() {
        Log.Logger = new LoggerConfiguration()
            .WriteTo.File("log.log")
            .MinimumLevel.Debug() // todo: config
            .CreateLogger()
        ;
    }

    static Vault BuildVault() {
        var envHome = RuntimeInformation.IsOSPlatform(OSPlatform.Windows)? "HOMEPATH" : "HOME";
        var home    = Environment.GetEnvironmentVariable(envHome);

        var vaultPath = Path.Join(home, Obsidian.VAULT_NAME);

        return new (vaultPath);
    }

    static (IApplication, Window) BuildUi(Vault vault, FileSystemWatcher watcher) {
        IApplication app = Application.Create();

        app.Init();

        Window window = new() { Title = "Copperminds dotnet" };
        var fileTable = BuildFileTable(vault, app, window, watcher);

        window.Add(fileTable);

        return (app, window);

    }

    static TableView BuildFileTable(Vault vault, IApplication app, Window window, FileSystemWatcher watcher) {
        
        var colonKey = new Key(KeyCode.ShiftMask | (KeyCode) ':');


        TableView tableView = new() {
            X             = 0,
            Y             = 0,
            Width         = Dim.Fill(),
            Height        = Dim.Fill(),
            FullRowSelect = true,
        };

        List<VaultFile> filtered = [];

        LoadTableData(vault, tableView, filtered);

        VaultFile? getFile() {
            int? row = tableView.Value?.SelectedCell.Y;


            if (row == null) {
                return null;
            }

            return filtered[row.Value];

        }


        watcher.Changed += (_, _) => { LoadTableData(vault, tableView, filtered); };
        watcher.Deleted += (_, _) => { LoadTableData(vault, tableView, filtered); };
        watcher.Created += (_, _) => { LoadTableData(vault, tableView, filtered); };
        watcher.Renamed += (_, _) => { LoadTableData(vault, tableView, filtered); };


        tableView.Activated += (_, args) => {

            var file = getFile();

            if (file == null) {
                return;
            }

            app.WithErrorBox(() => Obsidian.OpenFile(file.FileName));
        };
        
        tableView.HandlingHotKey += (_, args) => {
            args.Handled = true;

            var result = window.Prompt<TextField, string>(
                beginInitHandler: prompt => {
                    prompt.Title = "Command palette";

                    prompt.GetWrappedView().Width = 100;

                    // TODO: this doesn't work
                    prompt.GetWrappedView().Text  = ":";
                    prompt.GetWrappedView().ClearAllSelection();
                }
            );

            if (result == null) {
                return;
            }

            if (!result.StartsWith(":")) {
                result = ":" + result;
            }

            var file = getFile();

            if (file == null) {
                return;
            }

            app.WithErrorBox(() => RunCommands(file, ParseCommand(result)));

            Log.Debug("prompt result: {result}", result);
        };

        tableView.KeyBindings.Remove(Key.CursorUp);
        tableView.KeyBindings.Remove(Key.CursorDown);
        tableView.KeyBindings.Remove(Key.Enter);
        tableView.KeyBindings.Add   (Key.CursorUp,   [Command.Up,   Command.Activate]);
        tableView.KeyBindings.Add   (Key.CursorDown, [Command.Down, Command.Activate]);
        tableView.KeyBindings.Add   (Key.Enter,      Command.Activate);

        tableView.KeyBindings.Add   (colonKey, Command.HotKey);


        return tableView;
    }

    static void LoadTableData(Vault vault, TableView tableView, List<VaultFile> filtered) {

        DataTable dataTable = new() {};
        dataTable.Columns.AddRange([
            new DataColumn("Row",       typeof(int)),
            new DataColumn("File name", typeof(string)),
        ]);


        vault    .Rebuild();
        filtered .Clear();

        var files = vault.Files.Where(TableFilter).Select((f, i) => (f, i));

        foreach (var (f, i) in files) {

            filtered.Add(f);
            dataTable.Rows.Add(i, f.FileName);
        }

        Log.Debug("reload indedx");

        tableView.Table = new DataTableSource(dataTable);
        tableView.SetNeedsDraw();
        tableView.EnsureValidScrollOffsets();
        tableView.EnsureCursorIsVisible();
        

    }

    static bool TableFilter(VaultFile file) => file.NeedsSorting();

    static List<VaultCommand> ParseCommand(string input) {

        // input = ":a todo :s complete :t a b c def";

        var tokens   = Tokenizer.Tokenize(input);
        var commands = Parser.Parse(tokens);

        // foreach (var c in commands) {
        //     c.Debug();
        // }
        
        return commands;
    }

    static void RunCommands(VaultFile file, List<VaultCommand> commands) {

        foreach (var cmd in commands) {
            switch (cmd) {
                case SetInfo setInfo:
                    file.FmType.Set(FmType.Info);
                    break;

                case SetAction setAction:
                    file.FmType  .Set(FmType.Action);
                    file.FmAction.Set(setAction.Action);
                    break;

                case SetStatus setStatus:
                    file.FmStatus.Set(setStatus.Status);
                    break;

                case SetTags setTags:

                    if (!file.FmTags.Value.IsSome(out var values)) {
                        values = [];
                    }

                    values.AddRange(setTags.Tags);
                    file.FmTags.Set([..values.Distinct()]);

                    break;
                
                case DeleteFile:

                    if (commands.Count > 1) {
                        throw new Exception("Delete command must be the only command used");
                    }


                    #if Windows
                        FileSystem.DeleteFile(file.Path, UIOption.OnlyErrorDialogs, RecycleOption.SendToRecycleBin);
                    #else
                        Process.Start("trash-put", [file.Path]);
                    #endif
                    
                    break;

                default:
                    throw new Exception($"Unknown command: {cmd.GetType().Name}");
            }
        }
        
        // TODO: check if file has been modified before writing to disk
        file.WriteToDisk();
    }

}
static class AppExtension {
    public static void WithErrorBox(this IApplication app, Action func) {
        try {
            func();
        }
        catch (Exception e) {
            Log.Error(e, "Error while running");
            MessageBox.ErrorQuery(app, e.Message, "Ok");
        }
    }
}

