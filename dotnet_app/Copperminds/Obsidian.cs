
using System.Diagnostics;

namespace Copperminds;



public static class Obsidian {

    public const string VAULT_NAME = "Notes_dev"; // TODO: config
    
    public static void OpenFile(string filename) {
        var file  = Uri.EscapeDataString(filename);
        var vault = Uri.EscapeDataString(VAULT_NAME);

        Process.Start("obsidian", ["open", $"file={file}", $"vault={vault}"]);
    }

}