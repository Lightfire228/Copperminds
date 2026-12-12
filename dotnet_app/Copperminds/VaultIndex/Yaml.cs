using RustyOptions;
using YamlDotNet.RepresentationModel;

namespace Copperminds.VaultIndex;

public static class YamlUtils {
    public static string? GetYamlStringValue(YamlMappingNode fm, FmProperty prop) {
        var name = prop.GetKey();

        var contains = fm.GetValueOrNone(name ?? "");
        if (contains.IsNone) {
            return null;
        }

        var node = contains.Unwrap();

        return ToString(node);
    }

    
    public static List<string>? GetYamlStringList(YamlMappingNode fm, FmProperty prop) {
        var name = prop.GetKey();

        var contains = fm.GetValueOrNone(name ?? "");
        if (contains.IsNone) {
            return null;
        }

        var node = contains.Unwrap();

        return ToStringList(node);
    }

    public static string? ToString(YamlNode node) {

        switch (node) {
            case YamlScalarNode value:
                return value.Value;

            case YamlSequenceNode sequence:
                if (sequence.Count() != 1) {
                    throw new Exception($"Unable to read list as a single value: {node}");
                }

                return ToString(sequence[0]);
        }

        throw new Exception($"Unable to parse prop as string: {node}");

    }

    public static List<string>? ToStringList(YamlNode node) {

        if (node is not YamlSequenceNode sequence) {
            throw new Exception($"Unable to read prop as a list: {node}");
        }

        List<string?> result = [..sequence.Select(ToString)];

        return [..result.Where(x => x != null).Select(x => x!)];


    }


}