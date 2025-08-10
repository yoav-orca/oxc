use std::sync::LazyLock;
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

// Cache compiled regexes to avoid recompilation on every call
static DEFAULT_EXCLUDED_WORDS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    vec![
        Regex::new(r"^[0-9!-/:-@\[-`{-~]+$").expect("Invalid regex pattern for special characters"),
        Regex::new(r"^[A-Z_-]+$").expect("Invalid regex pattern for uppercase constants"),
        Regex::new(r"^\p{Emoji}+$").expect("Invalid regex pattern for emojis"),
    ]
});

/// JSX attributes that commonly contain user-facing text and should be internationalized.
/// These attributes are flagged even on native DOM elements because they display text to users.
static BLACKLISTED_JSX_ATTRIBUTES: &[&str] = &[
    "placeholder",  // Input field placeholder text
    "alt",          // Image alternative text for accessibility
    "aria-label",   // Accessibility labels read by screen readers
    "value",        // When used for user-visible values (not just form data)
    "title",        // Tooltip text that appears on hover
];

/// Native DOM elements where most attributes are allowed (since they're usually presentational).
/// Only user-facing text attributes (defined in BLACKLISTED_JSX_ATTRIBUTES) are flagged.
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

/// SVG elements where all attributes are allowed since SVG attributes are typically
/// coordinates, styles, or technical identifiers rather than user-facing text.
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

// Static array of excluded JSX attributes to avoid string allocations
static DEFAULT_EXCLUDED_JSX_ATTRIBUTES: &[&str] = &[
    "className",
    "styleName",
    "style",
    "type",
    "key",
    "id",
    "width",
    "height",
];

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

// Cache compiled regexes for callee patterns to avoid recompilation
static DEFAULT_EXCLUDED_CALLEES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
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
});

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
        DEFAULT_EXCLUDED_WORDS.iter().any(|regex| regex.is_match(trimmed))
    }

    fn should_skip_jsx_component(component_name: &str) -> bool {
        component_name == "Trans"
    }

    fn should_skip_jsx_attribute(attr_name: &str) -> bool {
        DEFAULT_EXCLUDED_JSX_ATTRIBUTES.contains(&attr_name)
    }

    /// DOM-aware attribute filtering logic for internationalization linting.
    ///
    /// This function implements sophisticated filtering based on HTML/SVG semantics:
    ///
    /// **SVG Elements**: All attributes are allowed since SVG attributes are typically
    /// presentational (coordinates, styles, IDs) rather than user-facing text.
    ///
    /// **Native DOM Elements**: Most attributes are allowed (className, style, type, etc.)
    /// but certain attributes that commonly contain user-facing text are blacklisted:
    /// - placeholder: Input field placeholder text
    /// - alt: Image alternative text
    /// - aria-label: Accessibility labels
    /// - title: Tooltip text
    /// - value: When used for user-visible values
    ///
    /// **Custom Components**: No attributes are automatically allowed since custom
    /// components may use any prop name for user-facing text. All string literals
    /// in custom component props should be flagged for review.
    ///
    /// This approach minimizes false positives while catching internationalization issues.
    fn is_allowed_dom_attr(tag_name: &str, attr_name: &str) -> bool {
        // SVG tags: allow all attributes (coordinates, styles, IDs are not user-facing)
        if SVG_TAGS.contains(&tag_name) {
            return true;
        }

        // Native DOM tags: allow all attributes EXCEPT blacklisted user-facing ones
        if NATIVE_DOM_TAGS.contains(&tag_name) {
            return !BLACKLISTED_JSX_ATTRIBUTES.contains(&attr_name);
        }

        // Custom components: flag all attributes for review (may contain user-facing text)
        false
    }

    fn should_skip_callee(callee_name: &str) -> bool {
        // First check simple string matches for performance
        if SIMPLE_EXCLUDED_CALLEES.contains(&callee_name) {
            return true;
        }
        // Then check regex patterns for complex matches
        DEFAULT_EXCLUDED_CALLEES.iter().any(|regex| regex.is_match(callee_name))
    }

    /// Common logic for checking excluded contexts with optional JSX attribute handling
    fn check_excluded_context_common(node: &AstNode<'_>, ctx: &LintContext<'_>, handle_jsx_attr: bool) -> bool {
        for ancestor in ctx.nodes().ancestors(node.id()) {
            match ancestor.kind() {
                // Skip import/export statements and TypeScript contexts
                AstKind::ImportDeclaration(_)
                | AstKind::ExportAllDeclaration(_)
                | AstKind::ExportNamedDeclaration(_)
                | AstKind::TSModuleDeclaration(_)
                | AstKind::TSLiteralType(_)
                | AstKind::TSEnumMember(_) => return true,

                // Handle JSX attributes with DOM-aware logic (only if requested)
                AstKind::JSXAttribute(attr) if handle_jsx_attr => {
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

                // Skip constant-like variable declarations, but only for direct string assignments
                AstKind::VariableDeclarator(declarator) => {
                    if let Some(id_name) = Self::get_binding_identifier_name(&declarator.id) {
                        if id_name.chars().all(|c| c.is_uppercase() || c == '_') {
                            // Only exclude direct string literal assignments, not function/component bodies
                            if let Some(init) = &declarator.init {
                                match init {
                                    // Only exclude direct string assignments: const API_URL = "value"
                                    oxc_ast::ast::Expression::StringLiteral(lit) => {
                                        // Check if the current node is this exact string literal
                                        if let AstKind::StringLiteral(current_lit) = node.kind() {
                                            if lit.span == current_lit.span {
                                                return true;
                                            }
                                        }
                                    }
                                    // Don't exclude content inside functions/arrow functions/JSX assigned to uppercase names
                                    _ => {}
                                }
                            }
                        }
                    }
                }

                _ => {}
            }
        }

        false
    }

    fn is_inside_excluded_context(node: &AstNode<'_>, ctx: &LintContext<'_>) -> bool {
        Self::check_excluded_context_common(node, ctx, true)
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
        // Use common logic but exclude JSX attribute handling for JSX text
        Self::check_excluded_context_common(node, ctx, false)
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

    // Additional test cases for different modes and edge cases
    let mut extended_pass = pass;
    extended_pass.extend(vec![
        // jsx-only mode: Regular string literals should pass
        ("const message = 'Hello World';", Some(serde_json::json!({ "mode": "jsx-only" }))),
        ("console.log('Debug message');", Some(serde_json::json!({ "mode": "jsx-only" }))),
        ("<input type='text' />", Some(serde_json::json!({ "mode": "jsx-only" }))),
        
        // all mode: Only constants and excluded functions should pass
        ("const API_URL = 'https://api.example.com';", Some(serde_json::json!({ "mode": "all" }))),
        ("console.log('Debug message');", Some(serde_json::json!({ "mode": "all" }))),
        ("const version = '1.0.0';", Some(serde_json::json!({ "mode": "all" }))),
        ("const emoji = '🚀';", Some(serde_json::json!({ "mode": "all" }))),
        // all mode: Uppercase constants should still be excluded even with same names as components
        ("const SSO = 'single-sign-on';", Some(serde_json::json!({ "mode": "all" }))),
        ("const API_CONFIG = 'api-configuration';", Some(serde_json::json!({ "mode": "all" }))),
        
        // Template literals with valid patterns
        ("const msg = `${API_VERSION}_${BUILD}`;", Some(serde_json::json!({ "should-validate-template": true }))),
        ("const path = `/${endpoint}`;", Some(serde_json::json!({ "should-validate-template": true }))),
        ("console.log(`Debug info: ${value}`);", Some(serde_json::json!({ "should-validate-template": true }))),
        
        // SVG and edge cases
        ("<svg><circle r='5' cx='10' cy='20' /></svg>", None),
        ("<svg><rect width='100' height='50' /></svg>", None),
        ("<div><Trans>Hello World</Trans></div>", None),
        ("const API_Key = 'sk-1234567890';", None),
        
        // Uppercase constant assignments should be excluded (the fix)
        ("const SSO_CONFIG = 'sso-enabled';", None),
        ("const API_ENDPOINT = 'https://api.example.com';", None),
        ("const DEBUG_MODE = 'development';", None),
    ]);

    let mut extended_fail = fail;
    extended_fail.extend(vec![
        // jsx-only mode failures
        ("<div>Hello World</div>", Some(serde_json::json!({ "mode": "jsx-only" }))),
        ("<CustomComponent placeholder='Enter text' />", Some(serde_json::json!({ "mode": "jsx-only" }))),
        ("<MyComponent placeholder='Enter your name' />", Some(serde_json::json!({ "mode": "jsx-only" }))),
        ("<CustomInput title='Field description' />", Some(serde_json::json!({ "mode": "jsx-only" }))),
        // jsx-only mode: uppercase components should still flag JSX content
        ("const SSO_COMPONENT = () => <div>SSO Settings</div>;", Some(serde_json::json!({ "mode": "jsx-only" }))),
        
        // all mode failures
        ("const message = 'Hello World';", Some(serde_json::json!({ "mode": "all" }))),
        ("<div>Hello World</div>", Some(serde_json::json!({ "mode": "all" }))),
        ("const greeting = \"Welcome to our app\";", Some(serde_json::json!({ "mode": "all" }))),
        ("alert('Important message');", Some(serde_json::json!({ "mode": "all" }))),
        // all mode: uppercase components should still flag JSX content AND non-constant strings
        ("const SSO_PANEL = () => <div>Configure SSO</div>;", Some(serde_json::json!({ "mode": "all" }))),
        ("const SETTINGS = { name: 'SSO Settings' };", Some(serde_json::json!({ "mode": "all" }))),
        
        // Template literal failures
        ("const msg = `Hello ${name}`;", Some(serde_json::json!({ "should-validate-template": true }))),
        ("const greeting = `Welcome to our app`;", Some(serde_json::json!({ "should-validate-template": true }))),
        ("const text = `Please enter your ${field}`;", Some(serde_json::json!({ "should-validate-template": true }))),
        
        // Edge case failures (JSX text content in jsx-text-only mode)
        ("<div><section><p>User visible text</p></section></div>", None),
        
        // CRITICAL: Components with uppercase names should still flag JSX text (regression test for the bug)
        ("const SSO = () => <div>Configure SSO settings</div>;", None),
        ("const API_COMPONENT = () => <p>Enter API credentials</p>;", None),
        ("const CONFIG_PANEL = () => <span>Configuration panel</span>;", None),
        ("const UPPERCASE_COMPONENT = ({ title }) => <div>{title}<p>Some user text</p></div>;", None),
        
        // Complex nested cases that triggered the original bug
        ("const SSO = ({ store }) => <ConfigBlock title='SSO' description={<>Enable SSO configuration</>} />;", None),
        ("const API_HANDLER = () => { return <div><h1>API Settings</h1><p>Configure your API</p></div>; };", None),
    ]);

    Tester::new(NoLiteralString::NAME, NoLiteralString::PLUGIN, extended_pass, extended_fail).test_and_snapshot();
}
