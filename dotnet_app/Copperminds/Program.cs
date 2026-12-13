
using System.Data;
using System.Runtime.InteropServices;
using Copperminds;
using Copperminds.VaultIndex;
using Microsoft.Extensions.Logging;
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

        Vault vault       = BuildVault();
        var (app, window) = BuildUi   (vault);

        using(app)
        using(window) {
            app.Run(window);
        }

    }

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

    static (IApplication, Window) BuildUi(Vault vault) {
        IApplication app = Application.Create();

        app.Init();

        Window window = new() { Title = "Copperminds dotnet" };

        window.Add(BuildFileTable(vault, app));

        return (app, window);

    }

    static TableView BuildFileTable(Vault vault, IApplication app) {
        
        DataTable dataTable = new() {};
        dataTable.Columns.AddRange([
            new DataColumn("Row",       typeof(int)),
            new DataColumn("File name", typeof(string)),
        ]);

        int i = 0;
        foreach (var f in vault.Files) {
            dataTable.Rows.Add(i++, f.FileName);
        }


        TableView tableView = new() {
            X             = 0,
            Y             = 0,
            Width         = Dim.Fill(),
            Height        = Dim.Fill(),
            Table         = new DataTableSource(dataTable),
            FullRowSelect = true,
        };

        tableView.Activated += (_, _) => {
            int? row = tableView.Value?.SelectedCell.Y;

            if (row == null) {
                return;
            }

            var filename = vault.Files[row.Value].FileName;

            app.WithErrorBox(() => Obsidian.OpenFile(filename));
        };
        
        tableView.KeyBindings.Remove(Key.CursorUp);
        tableView.KeyBindings.Remove(Key.CursorDown);
        tableView.KeyBindings.Add   (Key.CursorUp,   [Command.Up,   Command.Activate]);
        tableView.KeyBindings.Add   (Key.CursorDown, [Command.Down, Command.Activate]);

        // var colonKey = new Key(KeyCode.ShiftMask | (KeyCode) ':');

        // tableView.KeyBindings.Add(colonKey, Command);


        return tableView;
    }

    

}
static class AppExtension {
    public static void WithErrorBox(this IApplication app, Action func) {
        try {
            func();
        }
        catch (Exception e) {
            Log.Error(e, "Uncaught error");
            MessageBox.ErrorQuery(app, e.Message, "Ok");
        }
    }
}