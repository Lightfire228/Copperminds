using Microsoft.VisualBasic;
using RustyOptions;
using Serilog.Debugging;
using YamlDotNet.RepresentationModel;

namespace Copperminds.VaultIndex;

public enum FmProperty {
    Type,
    Action,
    Status,
    Tags,
}

public enum FmType {
    Info,
    Action,
}

public enum FmAction {
    Todo,
    Backlog,
    MaybeSomeday,
    WaitingFor,
}

public enum FmStatus {
    Archived,
    Archive,
    Complete,
    Completed,
}


public static class FmExtensions {

    public static string? GetKey(this FmProperty prop) => prop switch {
        FmProperty.Type   => "type",
        FmProperty.Action => "action",
        FmProperty.Status => "status",
        FmProperty.Tags   => "tags",
        _                 => null,
    };

    public static string? GetKey(this FmType prop) => prop switch {
        FmType.Info   => "info",
        FmType.Action => "action",
        _             => null,
    };

    public static string? GetKey(this FmAction prop) => prop switch {
        FmAction.Todo         => "todo",
        FmAction.Backlog      => "backlog",
        FmAction.MaybeSomeday => "maybe_someday",
        FmAction.WaitingFor   => "waiting_for",
        _                     => null,
    };

    public static string? GetKey(this FmStatus prop) => prop switch {
        FmStatus.Archived  => "archived",
        FmStatus.Archive   => "archive",
        FmStatus.Complete  => "complete",
        FmStatus.Completed => "completed",
        _                  => null,
    };

    public static string? GetAlias(this FmType prop) => prop switch {
        FmType.Info   => "i",
        FmType.Action => "a",
        _             => null,
    };

    public static string? GetAlias(this FmAction prop) => prop switch {
        FmAction.Todo         => "t",
        FmAction.Backlog      => "b",
        FmAction.MaybeSomeday => "m",
        FmAction.WaitingFor   => "w",
        _                     => null,
    };

    public static string? GetAlias(this FmStatus prop) => prop switch {
        FmStatus.Archived  => "a",
        FmStatus.Completed => "c",
        _                  => null,
    };

    public static Option<T> ParseProp<T>(string? value) where T: struct, Enum {
        if (value == null) {
            return default;
        }

        Dictionary<string, T> values = Enum.GetValues<T>()
            .ToList      ()
            .Select      (x => (GetKey(x), x))
            .ToDictionary()
        ;

        if (!values.TryGetValue(value, out var result)) {
            return default;
        }

        return new(result);
    }

    public static Option<T> ParsePropAlias<T>(string? value) where T: struct, Enum {
        if (value == null) {
            return default;
        }

        Dictionary<string, T> values = Enum.GetValues<T>()
            .ToList      ()
            .Select      (x => (GetAlias(x), x))
            .Where       (x => x.Item1 != null)
            .ToDictionary()
        ;

        if (!values.TryGetValue(value, out var result)) {
            return default;
        }

        return new(result);
    }

    public static void WriteToFm<T>(T t, YamlMappingNode fm, FmProperty prop) where T: struct, Enum {
        var key   = prop.GetKey() ?? throw new Exception($"Unable to get key: {t}");
        var value = GetKey(t);

        fm.Children[key] = value;
    }

    static string GetKey<T>(T t) where T: struct, Enum {
        try {
            dynamic value = t;
            return (string) FmExtensions.GetKey(value);
        }
        // TODO: filter catch to "method not found exception"
        catch {
            throw new Exception($"Type '{typeof(T).Name}' does not have an 'FmExtensions.GetKey(this) -> string?' function");
        }

    }

    static string GetAlias<T>(T t) where T: struct, Enum {
        try {
            dynamic value = t;
            return (string) FmExtensions.GetAlias(value);
        }
        // TODO: filter catch to "method not found exception"
        catch {
            throw new Exception($"Type '{typeof(T).Name}' does not have an 'FmExtensions.GetAlias(this) -> string?' function");
        }

    }
}

public class UnknownFmProp: Exception {
    
    public UnknownFmProp(object value)
        : this(value, null)
    {}
    public UnknownFmProp(object value, Exception? inner)
        : base($"Unknown Frontmatter Property of type '{value.GetType().Name}': value '{value}'", inner)
    {}
}

public class FmProp<T>
where
    T: notnull
{
    public Option<T> Value    { get; set; } = default;
    public bool      Modified { get; set; }

    public static FmProp<List<string>> GetPropList(YamlMappingNode fm, FmProperty prop) {
        
        var value = YamlUtils.GetYamlStringList(fm, prop);

        return new () {
            Value    = value != null? new(value) : default,
            Modified = false,
        };
    }

    public static FmProp<X> GetProp<X>(YamlMappingNode fm, FmProperty prop)
    where
        X: struct, Enum 
    =>
        new () {
            Value    = FmExtensions.ParseProp<X>(YamlUtils.GetYamlStringValue(fm, prop)),
            Modified = false,
        }
    ;

    public static FmProp<T> None(bool modified = false) => new() {
        Value    = default,
        Modified = modified,
    };


    public bool Eq(T value) => Value == new Option<T>(value);

    public bool WriteToFm(YamlMappingNode fm, FmProperty prop, Func<T, YamlNode> getYamlValue) {
        if (!Modified) {
            return false;
        }

        var key = prop.GetKey() ?? throw new Exception($"No key for property: {prop}");
        Modified = false;

        if (Value.IsSome(out var value)) {
            fm.Children[key] = getYamlValue(value);

        }
        else {
            fm.Children.Remove(key);
        }

        Modified = false;
        return true;
    }

    public void Set(T t) {
        Modified = true;
        Value    = new(t);
    }
}

