use std::borrow::Cow;
use std::collections::BTreeSet;

use super::{Context, Module};
use crate::formatter::{StringFormatter, string_formatter::StringFormatterError};
use crate::segment::Segment;

pub(super) type MappedValue<'a> = Option<Result<Cow<'a, str>, StringFormatterError>>;

/// A configured module type whose formatting is driven by variable mappings.
///
/// Each definition owns its configuration, render context, and any private state.
/// The formatter caches mapped variables; definitions can cache acquisition shared
/// by different variables themselves.
pub(super) trait ModuleDefinition<'a>: Sync {
    const NAME: &'static str;

    type Config;

    fn new(context: &'a Context<'a>, config: Self::Config) -> Self;
    fn context(&self) -> &'a Context<'a>;
    fn format(&self) -> &'a str;

    fn is_active(&self) -> bool;

    fn map_meta(&self, variable: &str, variables: &BTreeSet<String>) -> Option<&'a str>;

    fn map_style(&self, variable: &str) -> MappedValue<'_>;

    /// Map structured output before falling back to plain-text variables.
    fn map_variables_to_segments(
        &self,
        _variable: &str,
    ) -> Option<Result<Vec<Segment>, StringFormatterError>> {
        None
    }

    fn map(&self, variable: &str) -> MappedValue<'_>;

    /// Render using a fresh definition, so private caches belong to this render.
    fn module(context: &'a Context<'a>, config: Self::Config) -> Option<Module<'a>>
    where
        Self: Sized,
    {
        Self::new(context, config).render()
    }

    /// Shared formatting for an instance bound to a single render context.
    fn render(&self) -> Option<Module<'a>> {
        if !self.is_active() {
            return None;
        }
        let context = self.context();
        let mut module = context.new_module(Self::NAME);
        let parsed = StringFormatter::new(self.format()).and_then(|formatter| {
            formatter
                .map_meta(|variable, variables| self.map_meta(variable, variables))
                .map_style(|variable| self.map_style(variable))
                .map_variables_to_segments(|variable| self.map_variables_to_segments(variable))
                .map(|variable| self.map(variable))
                .parse(None, Some(context))
        });

        module.set_segments(match parsed {
            Ok(segments) => segments,
            Err(error) => {
                log::warn!("Error in module `{}`:\n{error}", Self::NAME);
                return None;
            }
        });

        Some(module)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::segment::Segment;
    use crate::test::ModuleRenderer;
    use nu_ansi_term::Color;

    struct WithSegments<'a> {
        context: &'a Context<'a>,
        text: &'static str,
    }

    impl<'a> ModuleDefinition<'a> for WithSegments<'a> {
        const NAME: &'static str = "zig";
        type Config = ();

        fn new(context: &'a Context<'a>, _: Self::Config) -> Self {
            Self {
                context,
                text: "structured",
            }
        }

        fn context(&self) -> &'a Context<'a> {
            self.context
        }

        fn format(&self) -> &'a str {
            "$segments $text"
        }

        fn is_active(&self) -> bool {
            true
        }

        fn map_meta(&self, _: &str, _: &BTreeSet<String>) -> Option<&'a str> {
            None
        }

        fn map_style(&self, _: &str) -> MappedValue<'_> {
            None
        }

        fn map_variables_to_segments(
            &self,
            variable: &str,
        ) -> Option<Result<Vec<Segment>, StringFormatterError>> {
            (variable == "segments")
                .then(|| Ok(Segment::from_text(Some(Color::Red.into()), self.text)))
        }

        fn map(&self, _: &str) -> MappedValue<'_> {
            Some(Ok("fallback".into()))
        }
    }

    #[test]
    fn segment_mapping_preserves_style_and_precedes_text_mapping() {
        let context = ModuleRenderer::new("zig").into();
        let module = WithSegments::module(&context, ()).unwrap();

        assert_eq!(
            module.to_string(),
            format!("{} fallback", Color::Red.paint("structured"))
        );
    }
}
