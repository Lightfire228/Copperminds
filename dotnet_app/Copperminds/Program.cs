
using System.Data;
using System.Runtime.InteropServices;
using Copperminds;
using Copperminds.VaultIndex;
using Microsoft.Extensions.Logging;
using Serilog;
using Terminal.Gui.App;
using Terminal.Gui.Input;
using Terminal.Gui.ViewBase;
using Terminal.Gui.Views;

Log.Logger = new LoggerConfiguration()
    .WriteTo.File("log.log")
    .MinimumLevel.Debug() // todo: config
    .CreateLogger()
;

var envHome = RuntimeInformation.IsOSPlatform(OSPlatform.Windows)? "HOMEPATH" : "HOME";
var home    = Environment.GetEnvironmentVariable(envHome);

var vaultPath = Path.Join(home, Obsidian.VAULT_NAME);

Vault vault = new (vaultPath);


using IApplication app = Application.Create();

app.Init();

using Window window = new() { Title = "Copperminds dotnet" };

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
window.Add(tableView);

tableView.Accepted += (_, _) => {
    int? row = tableView.Value?.SelectedCell.Y;

    if (row == null) {
        return;
    }

    var filename = vault.Files[row.Value].FileName;

    app.WithErrorBox(() => Obsidian.OpenFile(filename));
};


// TODO: not sure if i can keep focus on windows
// if not, might just wanna only send the open command on enter
tableView.KeyBindings.Remove(Key.CursorUp);
tableView.KeyBindings.Remove(Key.CursorDown);
tableView.KeyBindings.Add   (Key.CursorUp,   [Command.Up,   Command.Accept]);
tableView.KeyBindings.Add   (Key.CursorDown, [Command.Down, Command.Accept]);



app.Run(window);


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


