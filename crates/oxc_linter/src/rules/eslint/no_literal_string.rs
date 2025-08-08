use lazy_regex::Regex;
use oxc_ast::{
    AstKind,
    ast::{JSXAttributeName, JSXElementName, StringLiteral},
};
use oxc_diagnostics::OxcDiagnostic;
use oxc_macros::declare_oxc_lint;
use oxc_span::Span;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode {
    JsxTextOnly,
    JsxOnly,
    All,
}

use crate::{AstNode, context::LintContext, rule::Rule};

fn no_literal_string_diagnostic(span: Span) -> OxcDiagnostic {
    OxcDiagnostic::warn("Literal string found")
        .with_help("Replace literal string with internationalization function")
        .with_label(span)
}

fn get_default_excluded_words() -> Vec<Regex> {
    vec![
        Regex::new(r"^[0-9!-/:-@\[-`{-~]+$").expect("Invalid regex pattern for special characters"),
        Regex::new(r"^[A-Z_-]+$").expect("Invalid regex pattern for uppercase constants"),
        Regex::new(r"^\p{Emoji}+$").expect("Invalid regex pattern for emojis"),
    ]
}

// These are the JSX attributes that SHOULD be internationalized when they contain user-facing text
static BLACKLISTED_JSX_ATTRIBUTES: &[&str] = &[
    "placeholder",
    "alt",
    "aria-label",
    "value", // when used for user-visible values
    "title",
];

// Native DOM tags - attributes on these tags are allowed EXCEPT for blacklisted ones
static NATIVE_DOM_TAGS: &[&str] = &[
    "a",
    "abbr",
    "acronym",
    "address",
    "applet",
    "area",
    "article",
    "aside",
    "audio",
    "b",
    "base",
    "basefont",
    "bdi",
    "bdo",
    "big",
    "blockquote",
    "body",
    "br",
    "button",
    "canvas",
    "caption",
    "center",
    "cite",
    "code",
    "col",
    "colgroup",
    "data",
    "datalist",
    "dd",
    "del",
    "details",
    "dfn",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "em",
    "embed",
    "fieldset",
    "figcaption",
    "figure",
    "font",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "i",
    "iframe",
    "img",
    "input",
    "ins",
    "kbd",
    "label",
    "legend",
    "li",
    "link",
    "main",
    "map",
    "mark",
    "meta",
    "meter",
    "nav",
    "noframes",
    "noscript",
    "object",
    "ol",
    "optgroup",
    "option",
    "output",
    "p",
    "param",
    "picture",
    "pre",
    "progress",
    "q",
    "rp",
    "rt",
    "ruby",
    "s",
    "samp",
    "script",
    "section",
    "select",
    "small",
    "source",
    "span",
    "strike",
    "strong",
    "style",
    "sub",
    "summary",
    "sup",
    "svg",
    "table",
    "tbody",
    "td",
    "template",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "time",
    "title",
    "tr",
    "track",
    "tt",
    "u",
    "ul",
    "var",
    "video",
    "wbr",
];

// SVG tags - all attributes on SVG tags are allowed
static SVG_TAGS: &[&str] = &[
    "a",
    "animate",
    "animateMotion",
    "animateTransform",
    "circle",
    "clipPath",
    "color-profile",
    "defs",
    "desc",
    "discard",
    "ellipse",
    "feBlend",
    "feColorMatrix",
    "feComponentTransfer",
    "feComposite",
    "feConvolveMatrix",
    "feDiffuseLighting",
    "feDisplacementMap",
    "feDistantLight",
    "feDropShadow",
    "feFlood",
    "feFuncA",
    "feFuncB",
    "feFuncG",
    "feFuncR",
    "feGaussianBlur",
    "feImage",
    "feMerge",
    "feMergeNode",
    "feMorphology",
    "feOffset",
    "fePointLight",
    "feSpecularLighting",
    "feSpotLight",
    "feTile",
    "feTurbulence",
    "filter",
    "foreignObject",
    "g",
    "hatch",
    "hatchpath",
    "image",
    "line",
    "linearGradient",
    "marker",
    "mask",
    "mesh",
    "meshgradient",
    "meshpatch",
    "meshrow",
    "metadata",
    "mpath",
    "path",
    "pattern",
    "polygon",
    "polyline",
    "radialGradient",
    "rect",
    "script",
    "set",
    "solidcolor",
    "stop",
    "style",
    "svg",
    "switch",
    "symbol",
    "text",
    "textPath",
    "title",
    "tspan",
    "unknown",
    "use",
    "view",
];

fn get_default_excluded_jsx_attributes() -> Vec<String> {
    vec![
        "className".to_string(),
        "styleName".to_string(),
        "style".to_string(),
        "type".to_string(),
        "key".to_string(),
        "id".to_string(),
        "width".to_string(),
        "height".to_string(),
    ]
}

// Keep complex patterns as regex, convert simple ones to HashSet
static SIMPLE_EXCLUDED_CALLEES: &[&str] = &[
    "t",
    "require",
    "postMessage",
    "dispatch",
    "commit",
    "includes",
    "indexOf",
    "endsWith",
    "startsWith",
    "log",
    "warn",
    "error",
    "info",
    "debug",
];

fn get_default_excluded_callees() -> Vec<Regex> {
    vec![
        Regex::new(r"^i18n(ext)?$").expect("Invalid regex for i18n pattern"),
        Regex::new(r"^.*\.addEventListener$").expect("Invalid regex for addEventListener pattern"),
        Regex::new(r"^.*\.removeEventListener$")
            .expect("Invalid regex for removeEventListener pattern"),
        Regex::new(r"^(document\.)?getElementById$")
            .expect("Invalid regex for getElementById pattern"),
        // Console methods
        Regex::new(r"^console\.(log|warn|error|info|debug)$")
            .expect("Invalid regex for console methods"),
    ]
}

#[derive(Debug, Clone)]
pub struct NoLiteralString {
    mode: Mode,
    should_validate_template: bool,
}

impl Default for NoLiteralString {
    fn default() -> Self {
        Self { mode: Mode::JsxTextOnly, should_validate_template: false }
    }
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallows literal strings that should be internationalized.
    /// This rule helps identify hardcoded strings in your code that should be replaced
    /// with internationalization functions like `t()` or `i18n()`.
    ///
    /// ### Why is this bad?
    ///
    /// Hardcoded strings make applications difficult to internationalize and maintain.
    /// All user-facing strings should go through an internationalization system to
    /// support multiple languages and locales.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    /// ```js
    /// const message = "Hello World";
    /// const element = <div>Welcome to our app</div>;
    /// console.log("User clicked button");
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    /// ```js
    /// const message = t("hello_world");
    /// const element = <div>{t("welcome_message")}</div>;
    /// console.log("User clicked button"); // OK if console logs are excluded
    /// const CONFIG = "API_URL"; // OK for constants
    /// ```
    NoLiteralString,
    eslint,
    restriction
);

impl Rule for NoLiteralString {
    fn from_configuration(value: Value) -> Self {
        let mode = match value.get("mode").and_then(Value::as_str).unwrap_or("jsx-text-only") {
            "jsx-only" => Mode::JsxOnly,
            "all" => Mode::All,
            _ => Mode::JsxTextOnly,
        };

        let should_validate_template =
            value.get("should-validate-template").and_then(Value::as_bool).unwrap_or(false);

        Self { mode, should_validate_template }
    }

    fn run<'a>(&self, node: &AstNode<'a>, ctx: &LintContext<'a>) {
        match node.kind() {
            AstKind::StringLiteral(literal) => {
                self.check_string_literal(node, literal, ctx);
            }
            AstKind::JSXText(jsx_text) => {
                Self::check_jsx_text(node, jsx_text, ctx);
            }
            AstKind::TemplateLiteral(template) => {
                if self.should_validate_template {
                    Self::check_template_literal(node, template, ctx);
                }
            }
            _ => {}
        }
    }
}

impl NoLiteralString {
    fn is_valid_literal(value: &str) -> bool {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return true;
        }

        // Check against excluded word patterns
        get_default_excluded_words().iter().any(|regex| regex.is_match(trimmed))
    }

    fn should_skip_jsx_component(component_name: &str) -> bool {
        component_name == "Trans"
    }

    fn should_skip_jsx_attribute(attr_name: &str) -> bool {
        get_default_excluded_jsx_attributes().contains(&attr_name.to_string())
    }

    fn is_allowed_dom_attr(tag_name: &str, attr_name: &str) -> bool {
        // SVG tags: allow all attributes
        if SVG_TAGS.contains(&tag_name) {
            return true;
        }

        // Native DOM tags: allow all attributes EXCEPT blacklisted ones
        if NATIVE_DOM_TAGS.contains(&tag_name) {
            return !BLACKLISTED_JSX_ATTRIBUTES.contains(&attr_name);
        }

        // Custom components: don't allow any attributes (should be flagged)
        false
    }

    fn should_skip_callee(callee_name: &str) -> bool {
        // First check simple string matches for performance
        if SIMPLE_EXCLUDED_CALLEES.contains(&callee_name) {
            return true;
        }
        // Then check regex patterns for complex matches
        get_default_excluded_callees().iter().any(|regex| regex.is_match(callee_name))
    }

    fn is_inside_excluded_context(node: &AstNode<'_>, ctx: &LintContext<'_>) -> bool {
        // Check ancestors for excluded contexts
        for ancestor in ctx.nodes().ancestors(node.id()) {
            match ancestor.kind() {
                // Skip import/export statements and TypeScript contexts
                AstKind::ImportDeclaration(_)
                | AstKind::ExportAllDeclaration(_)
                | AstKind::ExportNamedDeclaration(_)
                | AstKind::TSModuleDeclaration(_)
                | AstKind::TSLiteralType(_)
                | AstKind::TSEnumMember(_) => return true,

                // Handle JSX attributes with DOM-aware logic
                AstKind::JSXAttribute(attr) => {
                    let attr_name = match &attr.name {
                        JSXAttributeName::Identifier(ident) => &ident.name,
                        JSXAttributeName::NamespacedName(namespaced) => &namespaced.name.name,
                    };

                    // First check if this attribute is explicitly excluded by user config
                    if Self::should_skip_jsx_attribute(attr_name) {
                        return true;
                    }

                    // Find the JSX element this attribute belongs to
                    if let Some(jsx_element_ancestor) = ctx
                        .nodes()
                        .ancestors(ancestor.id())
                        .find(|a| matches!(a.kind(), AstKind::JSXElement(_)))
                    {
                        if let AstKind::JSXElement(element) = jsx_element_ancestor.kind() {
                            let tag_name = match &element.opening_element.name {
                                JSXElementName::Identifier(ident) => &ident.name,
                                JSXElementName::IdentifierReference(ident) => &ident.name,
                                _ => continue,
                            };

                            // Apply DOM-aware attribute filtering
                            // If this attribute is allowed on this tag, then exclude it from linting
                            if Self::is_allowed_dom_attr(tag_name, attr_name) {
                                return true;
                            }
                            // If this attribute is NOT allowed on this tag, then it should be flagged
                            // (don't return true, let it continue to be checked)
                        }
                    }
                }

                // Skip function calls to excluded callees
                AstKind::CallExpression(call) => {
                    if let Some(callee_name) = Self::get_callee_name(call) {
                        if Self::should_skip_callee(&callee_name) {
                            return true;
                        }
                    }
                }

                // Skip object property keys
                AstKind::PropertyDefinition(prop) => {
                    if let Some(key_name) = Self::get_property_key_name(&prop.key) {
                        // Default behavior - check if it's uppercase constant
                        if key_name.chars().all(|c| c.is_uppercase() || c == '_') {
                            return true;
                        }
                    }
                }

                // Skip object literal properties
                AstKind::ObjectProperty(prop) => {
                    if let Some(key_name) = Self::get_property_key_name(&prop.key) {
                        // Default behavior - check if it's uppercase constant
                        if key_name.chars().all(|c| c.is_uppercase() || c == '_') {
                            return true;
                        }
                    }
                }

                // Skip constant-like variable declarations
                AstKind::VariableDeclarator(declarator) => {
                    if let Some(id_name) = Self::get_binding_identifier_name(&declarator.id) {
                        if id_name.chars().all(|c| c.is_uppercase() || c == '_') {
                            return true;
                        }
                    }
                }

                _ => {}
            }
        }

        false
    }

    fn get_callee_name(call: &oxc_ast::ast::CallExpression) -> Option<String> {
        match &call.callee {
            oxc_ast::ast::Expression::Identifier(ident) => Some(ident.name.to_string()),
            oxc_ast::ast::Expression::StaticMemberExpression(member) => {
                // Handle cases like console.log, document.getElementById, etc.
                if let oxc_ast::ast::Expression::Identifier(obj) = &member.object {
                    Some(format!("{}.{}", obj.name, member.property.name))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn get_property_key_name(key: &oxc_ast::ast::PropertyKey) -> Option<String> {
        match key {
            oxc_ast::ast::PropertyKey::StaticIdentifier(ident) => Some(ident.name.to_string()),
            oxc_ast::ast::PropertyKey::StringLiteral(lit) => Some(lit.value.to_string()),
            oxc_ast::ast::PropertyKey::NumericLiteral(lit) => Some(lit.value.to_string()),
            _ => None,
        }
    }

    fn get_binding_identifier_name(pattern: &oxc_ast::ast::BindingPattern) -> Option<String> {
        match &pattern.kind {
            oxc_ast::ast::BindingPatternKind::BindingIdentifier(ident) => {
                Some(ident.name.to_string())
            }
            _ => None,
        }
    }

    fn check_string_literal(
        &self,
        node: &AstNode<'_>,
        literal: &StringLiteral,
        ctx: &LintContext<'_>,
    ) {
        // In jsx-text-only mode, ONLY check JSX text content, not string literals at all
        if self.mode == Mode::JsxTextOnly {
            // Don't check regular string literals in jsx-text-only mode
            return;
        }

        // Skip if we're in jsx-only mode and this isn't in JSX context
        if self.mode == Mode::JsxOnly && !Self::is_in_jsx_context(node, ctx) {
            return;
        }

        if Self::is_valid_literal(&literal.value) {
            return;
        }

        if Self::is_inside_excluded_context(node, ctx) {
            return;
        }

        ctx.diagnostic(no_literal_string_diagnostic(literal.span));
    }

    fn check_jsx_text(node: &AstNode<'_>, jsx_text: &oxc_ast::ast::JSXText, ctx: &LintContext<'_>) {
        let trimmed = jsx_text.value.trim();

        if trimmed.is_empty() {
            return;
        }

        if Self::is_valid_literal(&jsx_text.value) {
            return;
        }

        // For JSX text, check if we're in an excluded JSX component
        for ancestor in ctx.nodes().ancestors(node.id()) {
            if let AstKind::JSXElement(element) = ancestor.kind() {
                match &element.opening_element.name {
                    JSXElementName::Identifier(ident) => {
                        // Skip if this JSX element is excluded (like Trans component)
                        if Self::should_skip_jsx_component(&ident.name) {
                            return;
                        }
                    }
                    JSXElementName::IdentifierReference(ident) => {
                        // Skip if this JSX element is excluded (like Trans component)
                        if Self::should_skip_jsx_component(&ident.name) {
                            return;
                        }
                    }
                    _ => {}
                }
                // Stop at the first JSXElement - we only care about the direct parent
                break;
            }
        }

        // Skip other excluded contexts (but not the JSX element check above)
        if Self::is_inside_other_excluded_context(node, ctx) {
            return;
        }

        ctx.diagnostic(no_literal_string_diagnostic(jsx_text.span));
    }

    fn is_inside_other_excluded_context(node: &AstNode<'_>, ctx: &LintContext<'_>) -> bool {
        // Check ancestors for excluded contexts (excluding JSX elements which are handled separately for JSX text)
        for ancestor in ctx.nodes().ancestors(node.id()) {
            match ancestor.kind() {
                // Skip import/export statements and TypeScript contexts
                AstKind::ImportDeclaration(_)
                | AstKind::ExportAllDeclaration(_)
                | AstKind::ExportNamedDeclaration(_)
                | AstKind::TSModuleDeclaration(_)
                | AstKind::TSLiteralType(_)
                | AstKind::TSEnumMember(_) => return true,

                // Skip function calls to excluded callees
                AstKind::CallExpression(call) => {
                    if let Some(callee_name) = Self::get_callee_name(call) {
                        if Self::should_skip_callee(&callee_name) {
                            return true;
                        }
                    }
                }

                // Skip object literal properties
                AstKind::ObjectProperty(prop) => {
                    if let Some(key_name) = Self::get_property_key_name(&prop.key) {
                        // Default behavior - check if it's uppercase constant
                        if key_name.chars().all(|c| c.is_uppercase() || c == '_') {
                            return true;
                        }
                    }
                }

                // Skip constant-like variable declarations
                AstKind::VariableDeclarator(declarator) => {
                    if let Some(id_name) = Self::get_binding_identifier_name(&declarator.id) {
                        if id_name.chars().all(|c| c.is_uppercase() || c == '_') {
                            return true;
                        }
                    }
                }

                _ => {}
            }
        }

        false
    }

    fn check_template_literal(
        node: &AstNode<'_>,
        template: &oxc_ast::ast::TemplateLiteral,
        ctx: &LintContext<'_>,
    ) {
        if Self::is_inside_excluded_context(node, ctx) {
            return;
        }

        for quasi in &template.quasis {
            let value = &quasi.value.raw;
            if !Self::is_valid_literal(value) {
                ctx.diagnostic(no_literal_string_diagnostic(quasi.span));
            }
        }
    }

    fn is_in_jsx_context(node: &AstNode<'_>, ctx: &LintContext<'_>) -> bool {
        for ancestor in ctx.nodes().ancestors(node.id()) {
            match ancestor.kind() {
                AstKind::JSXElement(_) | AstKind::JSXFragment(_) => return true,
                _ => {}
            }
        }
        false
    }
}

#[test]
fn test() {
    use crate::tester::Tester;

    let pass = vec![
        // Constants (uppercase)
        ("const API_URL = 'https://api.example.com';", None),
        ("const CONFIG_VALUE = 'production';", None),
        // Numbers and special characters
        ("const version = '1.0.0';", None),
        ("const regex = '/[0-9]+/';", None),
        // Empty or whitespace strings
        ("const empty = '';", None),
        ("const spaces = '   ';", None),
        // Internationalization function calls
        ("const message = t('hello_world');", None),
        ("const text = i18n('welcome_message');", None),
        // JSX attributes (string literals NOT flagged in jsx-text-only mode)
        ("<input type='text' />", None),
        ("<img width='100' height='50' />", None),
        ("<img alt='Profile picture' />", None),
        ("<button title='Click me' />", None),
        ("<div data-orca-id='notification-panel' />", None),
        // Excluded JSX components
        ("<Trans>Hello World</Trans>", None),
        // Import/export statements
        ("import something from 'module-name';", None),
        ("export * from 'other-module';", None),
        // TypeScript contexts
        ("enum Color { Red = 'red', Blue = 'blue' }", None),
        ("type Status = 'pending' | 'completed';", None),
        // Console and DOM methods (excluded callees)
        ("console.log('Debug message');", None),
        ("document.getElementById('my-id');", None),
        ("element.addEventListener('click', handler);", None),
        // Object properties with uppercase keys
        ("const config = { API_URL: 'http://localhost' };", None),
        // Emojis
        ("const emoji = '🚀';", None),
        ("const reaction = '👍👎';", None),
        // Regular string literals should pass in jsx-text-only mode (default)
        ("const message = 'Hello World';", None),
        ("const greeting = \"Welcome to our app\";", None),
        ("const obj = { message: 'Hello' };", None),
        ("alert('Important message');", None),
        ("setTitle('Page Title');", None),
    ];

    let fail = vec![
        // JSX text content (the default jsx-text-only mode flags these)
        ("<div>Hello World</div>", None),
        ("<p>Please enter your name</p>", None),
        ("<div className='container'>content</div>", None),
    ];

    // Test default configuration
    Tester::new(NoLiteralString::NAME, NoLiteralString::PLUGIN, pass, fail).test_and_snapshot();
}
