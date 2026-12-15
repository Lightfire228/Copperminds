using System.Net.Http.Headers;
using System.Text.RegularExpressions;
using YamlDotNet.RepresentationModel;
using YamlDotNet.Serialization;
using Vi = Copperminds.VaultIndex;

namespace Copperminds.VaultIndex;

public partial class Vault {
    
    [GeneratedRegex(@"^---\n(.*?)\n---\n(.*)", RegexOptions.Singleline)]
    private static partial Regex FmRegex();

    public List<VaultFile> Files { get; private set; } = [];

    public string          VaultPath { get; private set; }

    public Vault(string vaultPath) {

        VaultPath = vaultPath;

        Files = BuildIndex(vaultPath);
    }

    static List<VaultFile> BuildIndex(string vaultPath) => [..
        IterVault(vaultPath)
            .Select(f => {
                var file = ExtractFm(f);

                return file.Fm != null? new VaultFile() {
                    Path     = f.FullName,
                    Yaml     = file.Fm,
                    MdText   = file.Md,
                    FmType   = FmProp<FmType>      .GetProp<FmType>  (file.Fm, FmProperty.Type),
                    FmAction = FmProp<FmAction>    .GetProp<FmAction>(file.Fm, FmProperty.Action),
                    FmTags   = FmProp<List<string>>.GetPropList      (file.Fm, FmProperty.Tags),
                    FmStatus = FmProp<FmStatus>    .GetProp<FmStatus>(file.Fm, FmProperty.Status),
                }
                : VaultFile.NoFm(f.FullName, file.Md);
            })
            .OrderBy(x => x.FileName)
    ];

    public void Rebuild() {
        Files = BuildIndex(VaultPath);
    }


    // public void 

    #region static utils

    static string[] GetParts(string path) => path.Split(['/', '\\'], StringSplitOptions.RemoveEmptyEntries);

    static IEnumerable<FileInfo> IterVault(string vault) {
        
        List<string> ignore = [
            ".obsidian",
            "03 - Data",
        ];

        DirectoryInfo dir = new(vault);

        return dir.EnumerateFiles("*.md", new EnumerationOptions() {
            RecurseSubdirectories = true,
        })
            .Where(x => !GetParts(x.FullName).Any(x => ignore.Contains(x)))
        ;
    }

    static FileText ExtractFm(FileInfo file) {
        var text = File.ReadAllText(file.FullName);

        var match = FmRegex().Match(text);


        if (match == null) {
            return NoFm(text);
        }

        var deserializer = new DeserializerBuilder().Build();

        var fm = deserializer.Deserialize<YamlMappingNode>(match.Groups[1].Value);

        if (fm == null) {
            return NoFm(text);
        }

        return new() {
            Fm = fm,
            Md = match.Groups[2].Value,
        };

    }

    static FileText NoFm(string text) => new() {
        Fm = null,
        Md = text,
    };

    #endregion
}

public class FileText {
    public          YamlMappingNode? Fm { get; set; }
    public required string           Md { get; set; }
}




public partial class VaultFile {
    
    [GeneratedRegex(@"^([\d \-_]*|Untitled([\s\d\-_\(\)]*?)?)\.md")]
    private static partial Regex UnnamedRegex();

    public required string               Path     { get; set; }
    public required YamlMappingNode?     Yaml     { get; set; }
    public required string               MdText   { get; set; }
    public required FmProp<FmType>       FmType   { get; set; }
    public required FmProp<FmAction>     FmAction { get; set; }
    public required FmProp<List<string>> FmTags   { get; set; }
    public required FmProp<FmStatus>     FmStatus { get; set; }

    public static VaultFile NoFm(string path, string md) => new() {
        Path     = path,
        Yaml     = null,
        MdText   = md,
        FmType   = FmProp<FmType>      .None(),
        FmAction = FmProp<FmAction>    .None(),
        FmTags   = FmProp<List<string>>.None(),
        FmStatus = FmProp<FmStatus>    .None(),
    };

    public string FileName { get => System.IO.Path.GetFileName(Path); }


    public bool IsOpen() => 
        FmType.Eq(Vi.FmType.Action)
        && !(
              IsArchived() 
           || IsComplete()
        )
    ;



    public bool IsActionable       () => FmType.Eq(Vi.FmType.Action) && FmAction.Value.IsSome(out _);
    public bool NeedsType          () => FmType.Value.IsNone;
    public bool NeedsSorting       () => NeedsType() || NeedsActionAssigned() || IsUnnamed();
    public bool NeedsActionAssigned() => FmType.Eq(Vi.FmType.Action) && FmAction.Value.IsNone;
    public bool IsUnnamed          () => UnnamedRegex().IsMatch(FileName);
    public bool IsArchived         () => FmStatus.Eq(Vi.FmStatus.Archived)  || FmStatus.Eq(Vi.FmStatus.Archive);
    public bool IsComplete         () => FmStatus.Eq(Vi.FmStatus.Completed) || FmStatus.Eq(Vi.FmStatus.Complete);


    public void WriteToDisk() {
        bool modified = false;

        var yaml = Yaml ?? [];

        modified |= FmType  .WriteToFm(yaml, FmProperty.Type,   (type)   => type  .GetKey()!);
        modified |= FmAction.WriteToFm(yaml, FmProperty.Action, (action) => action.GetKey()!);
        modified |= FmStatus.WriteToFm(yaml, FmProperty.Status, (status) => status.GetKey()!);
        modified |= FmTags  .WriteToFm(yaml, FmProperty.Tags,   (tags)   => new YamlSequenceNode(tags.Select(x => new YamlScalarNode(x))));

        if (!modified) {
            return;
        }

        Yaml = yaml;

        if (Yaml == null || Yaml.Children.Count == 0) {
            File.WriteAllText(Path, MdText);
            return;
        }

        var serializer = new SerializerBuilder().WithIndentedSequences().Build();

        string text = $"---\n{serializer.Serialize(Yaml)}---\n{MdText}";
        File.WriteAllText(Path, text);
    }

}