//! Source tokens, grammar roles and region boundaries.

/// A token, its enclosing production, or an expected item in a diagnostic.
/// Names are classified as keywords only where the grammar requires one.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
#[non_exhaustive]
pub enum SyntaxKind {
    Eof,
    /// Source text rejected during lexing or recovery.
    Error,
    Comment,
    Ident,
    String,
    Int,
    Float,
    Spread,
    Bang,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    At,
    Dollar,
    Ampersand,
    Pipe,
    Equals,
    Colon,

    QueryKw,
    MutationKw,
    SubscriptionKw,
    FragmentKw,
    OnKw,
    SchemaKw,
    ScalarKw,
    TypeKw,
    InterfaceKw,
    ImplementsKw,
    UnionKw,
    EnumKw,
    InputKw,
    DirectiveKw,
    RepeatableKw,
    ExtendKw,
    TrueKw,
    FalseKw,
    NullKw,
    /// An uppercase directive location such as `FIELD_DEFINITION`.
    Location,

    Document,
    Definition,
    Description,
    OperationDefinition,
    OperationType,
    FragmentDefinition,
    FragmentName,
    FragmentSpread,
    TypeCondition,
    SelectionSet,
    Selection,
    Field,
    Alias,
    Arguments,
    Argument,
    VariableDefinitions,
    VariableDefinition,
    Variable,
    DefaultValue,
    Value,
    BooleanValue,
    NullValue,
    IntValue,
    FloatValue,
    StringValue,
    EnumValue,
    ListValue,
    ObjectValue,
    ObjectField,
    Name,
    NamedType,
    ListType,
    NonNullType,
    Directive,
    DirectiveDefinition,
    DirectiveExtension,
    DirectiveLocations,
    DirectiveLocation,
    SchemaDefinition,
    SchemaExtension,
    RootOperationTypeDefinition,
    TypeExtension,
    ScalarTypeDefinition,
    ScalarTypeExtension,
    ObjectTypeDefinition,
    ObjectTypeExtension,
    InterfaceTypeDefinition,
    InterfaceTypeExtension,
    UnionTypeDefinition,
    UnionTypeExtension,
    EnumTypeDefinition,
    EnumTypeExtension,
    InputObjectTypeDefinition,
    InputObjectTypeExtension,
    ImplementsInterfaces,
    FieldsDefinition,
    FieldDefinition,
    ArgumentsDefinition,
    UnionMemberTypes,
    EnumValuesDefinition,
    EnumValueDefinition,
    InputFieldsDefinition,
    InputValueDefinition,
}

impl SyntaxKind {
    /// Classify a single byte of GraphQL punctuation. The spread operator
    /// is recognized separately because it spans three bytes.
    #[must_use]
    pub fn punctuation(byte: u8) -> Option<Self> {
        Self::punctuation_kind(byte)
    }

    pub(super) const fn punctuation_kind(byte: u8) -> Option<Self> {
        Some(match byte {
            b'!' => Self::Bang,
            b'(' => Self::LParen,
            b')' => Self::RParen,
            b'{' => Self::LBrace,
            b'}' => Self::RBrace,
            b'[' => Self::LBracket,
            b']' => Self::RBracket,
            b',' => Self::Comma,
            b'@' => Self::At,
            b'$' => Self::Dollar,
            b'&' => Self::Ampersand,
            b'|' => Self::Pipe,
            b'=' => Self::Equals,
            b':' => Self::Colon,
            _ => return None,
        })
    }

    /// Look up a keyword spelling after establishing its grammatical role.
    #[must_use]
    pub fn keyword(word: &str) -> Option<Self> {
        Some(match word {
            "query" => Self::QueryKw,
            "mutation" => Self::MutationKw,
            "subscription" => Self::SubscriptionKw,
            "fragment" => Self::FragmentKw,
            "on" => Self::OnKw,
            "schema" => Self::SchemaKw,
            "scalar" => Self::ScalarKw,
            "type" => Self::TypeKw,
            "interface" => Self::InterfaceKw,
            "implements" => Self::ImplementsKw,
            "union" => Self::UnionKw,
            "enum" => Self::EnumKw,
            "input" => Self::InputKw,
            "directive" => Self::DirectiveKw,
            "repeatable" => Self::RepeatableKw,
            "extend" => Self::ExtendKw,
            "true" => Self::TrueKw,
            "false" => Self::FalseKw,
            "null" => Self::NullKw,
            "QUERY"
            | "MUTATION"
            | "SUBSCRIPTION"
            | "FIELD"
            | "FRAGMENT_DEFINITION"
            | "FRAGMENT_SPREAD"
            | "INLINE_FRAGMENT"
            | "VARIABLE_DEFINITION"
            | "DIRECTIVE_DEFINITION"
            | "SCHEMA"
            | "SCALAR"
            | "OBJECT"
            | "FIELD_DEFINITION"
            | "ARGUMENT_DEFINITION"
            | "INTERFACE"
            | "UNION"
            | "ENUM"
            | "ENUM_VALUE"
            | "INPUT_OBJECT"
            | "INPUT_FIELD_DEFINITION" => Self::Location,
            _ => return None,
        })
    }
}

/// The owning production and up to two enclosing roles. For example, the
/// name of a declared variable belongs to `Name` in `Variable` in `VariableDefinition`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Owner {
    pub kind: SyntaxKind,
    pub parent: Option<SyntaxKind>,
    pub grandparent: Option<SyntaxKind>,
}

impl Owner {
    #[must_use]
    pub const fn new(kind: SyntaxKind) -> Self {
        Self {
            kind,
            parent: None,
            grandparent: None,
        }
    }

    #[must_use]
    pub const fn child(self, kind: SyntaxKind) -> Self {
        Self {
            kind,
            parent: Some(self.kind),
            grandparent: self.parent,
        }
    }
}

/// Productions with paired [`Start`](crate::EventKind::Start) and
/// [`End`](crate::EventKind::End) events. For other productions, use [`Owner`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Region {
    SelectionSet,
    Arguments,
    VariableDefinition,
    ArgumentDefinition,
    ListType,
    ListValue,
    ObjectValue,
    Fragment,
    Enum,
    CompositeType,
    /// A field or enum value block. `implements` records an implements clause
    /// in the enclosing type's header.
    Fields {
        implements: bool,
    },
    /// The dollar sign and name of a variable declaration or reference.
    Variable {
        definition: bool,
    },
}
