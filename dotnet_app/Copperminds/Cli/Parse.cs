using System.Text.RegularExpressions;
using Markdig.Helpers;
using Serilog;

namespace Copperminds.Cli;

public class Tokenizer(string text) {
    public string Text { get; set; } = text;

    int cursor      = 0;
    int lexemeStart = 0;

    List<Token> results = [];

    public List<Token> Tokenize() {

        Log.Debug("parse command");
        
        results     = [];
        cursor      = 0;
        lexemeStart = 0;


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

        return results;

    }

    void ParseColon() {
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
        Regex re = new(@"[\w]+");

        var match = re.Match(Text[cursor..]);

        if (!match.Success) {
            return false;
        }

        results.Add(new Token() {
            Kind   = TokenKind.Identifier,
            Lexeme = match.Groups[0].Value,
        });

        cursor += match.Length;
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

