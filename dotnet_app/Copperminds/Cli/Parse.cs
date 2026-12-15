using System.Runtime.Intrinsics.X86;
using System.Text.RegularExpressions;
using Copperminds.VaultIndex;
using Markdig.Helpers;
using Microsoft.VisualBasic;
using Serilog;

namespace Copperminds.Cli;


public abstract class VaultCommand {
    public abstract void Debug();
}

public class SetInfo: VaultCommand {
    public override void Debug() => Log.Debug("SetInfo");
}

public class DeleteFile: VaultCommand {
    public override void Debug() => Log.Debug("DeleteFile");
}

public class SetType: VaultCommand {
    public required FmType Type { get; set; }

    public override void Debug() => Log.Debug("SetType ({type})", Type);
}

public class SetAction: VaultCommand {
    public required FmAction Action { get; set; }

    public override void Debug() => Log.Debug("SetAction ({action})", Action);
}

public class SetStatus: VaultCommand {
    public required FmStatus Status { get; set; }

    public override void Debug() => Log.Debug("SetStatus ({status})", Status);
}

public class SetTags: VaultCommand {
    public required List<string> Tags { get; set; }

    public override void Debug() => Log.Debug("SetTags ([{tags}])", string.Join(", ", Tags));
}


public class Tokenizer(string text) {
    public string Text { get; set; } = text;

    int cursor      = 0;
    int lexemeStart = 0;

    List<Token> results = [];

    public static List<Token> Tokenize(string text) {
        
        var tokenizer = new Tokenizer(text);

        tokenizer.Tokenize();

        return tokenizer.results;

    }

    void Tokenize() {

        while (cursor < Text.Length) {
            var ch = Text[cursor];

            switch (ch) {
                case ':':
                    ParseColon();
                    break;

                default:
                    throw new Exception($"Unknown char '{ch}'");
            }
            
        }
    }

    void ParseColon() {
        Log.Debug("Parse Colon");

        cursor++;
        results.Add(new Token() {
            Kind   = TokenKind.Colon,
            Lexeme = ":"
        });
        
        if (!ParseIdentifier()) {
            throw new Exception("Identifier Expected");
        }

        while (ParseIdentifier());
    }

    bool ParseIdentifier() {
        Regex re = new(@"^[a-zA-Z0-9_]\w*");

        var match = re.Match(Text[cursor..]);

        if (!match.Success) {
            return false;
        }

        var value = match.Groups[0].Value;

        results.Add(new Token() {
            Kind   = TokenKind.Identifier,
            Lexeme = value,
        });

        cursor += value.Length;
        SkipWhitespace();
        return true;
    }

    void SkipWhitespace() {
        while (cursor < Text.Length && Text[cursor].IsWhitespace()) {
            cursor++;
        }
    }
}

public class Token {
    public required TokenKind Kind   { get; set; }
    public required string    Lexeme { get; set; }
}

public enum TokenKind {
    Identifier,

    Colon,
    At,
    Plus, Minus,

    Text,
}



public class Parser(List<Token> tokens) {
    
    public List<Token> Tokens { get; set; } = tokens;

    int                cursor  = 0;
    List<VaultCommand> results = [];


    public static List<VaultCommand> Parse(List<Token> tokens) {
        
        // Log.Debug("Tokens: [\n{tokens}]", string.Join("\n", tokens.Select((x, i) => $"  - {i} Token ('{x.Kind}', {x.Lexeme})")));

        var parser = new Parser(tokens);

        parser.Parse();

        return parser.results;
        
    }

    void Parse() {


        
        while (cursor < Tokens.Count) {
            Log.Debug("cursor: {cursor}", cursor);

            var token = Tokens[cursor++];


            if (token.Kind != TokenKind.Colon) {
                throw new Exception($"Unknown command: '{token.Lexeme}'");
            }

            if (cursor >= Tokens.Count) {
                throw new Exception("Command missing target");
            }

            var target = Tokens[cursor++];

            switch (target.Lexeme) {
                case "a":

                    var value       = ParseValue();
                    var action      = FmExtensions.ParseProp     <FmAction>(value);
                    var actionAlias = FmExtensions.ParsePropAlias<FmAction>(value);

                    if (!(action.IsSome(out var fmAction) || actionAlias.IsSome(out fmAction))) {
                        throw new Exception($"Unknown action: '{value}'");
                    }

                    results.Add(new SetAction() {
                        Action = fmAction,
                    });

                    break;

                case "s":
                    value           = ParseValue();
                    var status      = FmExtensions.ParseProp     <FmStatus>(value);
                    var statusAlias = FmExtensions.ParsePropAlias<FmStatus>(value);

                    if (!(status.IsSome(out var fmStatus) || statusAlias.IsSome(out fmStatus))) {
                        throw new Exception($"Unknown status: '{value}'");
                    }

                    results.Add(new SetStatus() {
                        Status = fmStatus,
                    });

                    break;

                case "i":
                    results.Add(new SetInfo());
                    break;

                case "d":
                    results.Add(new DeleteFile());
                    break;

                case "t":

                    List<string> tags = [];

                    while (cursor < Tokens.Count) {
                        
                        token = Tokens[cursor];

                        if (token.Kind != TokenKind.Identifier) {
                            break;
                        }

                        cursor++;
                        tags.Add(token.Lexeme);
                    }

                    results.Add(new SetTags() {
                        Tags = tags,
                    });
                    break;

                default:
                    throw new Exception($"Unknown command target ':{target.Lexeme}'");
            }
        }
    }

    string ParseValue() {
        if (cursor >= Tokens.Count) {
            throw new Exception("Expected value");
        }

        var token = Tokens[cursor++];

        if (token.Kind != TokenKind.Identifier) {
            throw new Exception("Not a valid value");
        }

        return token.Lexeme;

    }

}