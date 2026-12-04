//! From the syntax of a data type to its logical type.

use crate::{AstNode, DataType, Name, children};
use chronicle_dialect::Dialect;
use chronicle_dialect::type_catalog::TypeForm;
use chronicle_syntax::{SyntaxElement, SyntaxKind};
use chronicle_types as logical;

impl DataType {
    /// What this type means in `dialect`: the logical type its spelling names there. A type the
    /// dialect's catalog does not spell (a user-defined one) is [`logical::DataType::Other`] with
    /// the name as written, upper-cased.
    pub fn logical(&self, dialect: &Dialect) -> logical::DataType {
        let words: Vec<String> = self
            .0
            .children_with_tokens()
            .filter_map(SyntaxElement::into_token)
            .filter(|token| token.kind() == SyntaxKind::Keyword)
            .map(|token| token.text().to_ascii_uppercase())
            .collect();
        // `T[]` is a type wrapping `T`: no words of its own, an inner type and a bracket.
        if words.is_empty()
            && let Some(element) = children::<DataType>(&self.0).next()
        {
            return logical::DataType::array_of(element.logical(dialect));
        }
        let spec = dialect.data_types().iter().find(|spec| {
            !words.is_empty()
                && spec
                    .words
                    .iter()
                    .map(|word| word.text())
                    .eq(words.iter().map(String::as_str))
        });
        let Some(spec) = spec else {
            return logical::DataType::Other(self.spelling());
        };
        match &spec.form {
            TypeForm::Fixed(data_type) => data_type.clone(),
            TypeForm::Decimal => {
                let mut sizes = self.sizes();
                let precision = sizes.next().and_then(|n| u32::try_from(n).ok());
                let scale = sizes.next().and_then(|n| u32::try_from(n).ok());
                logical::DataType::Decimal { precision, scale }
            }
            TypeForm::Text => logical::DataType::String {
                max_len: self.sizes().next(),
            },
            TypeForm::Array => {
                let element = children::<DataType>(&self.0).next().map_or_else(
                    || logical::DataType::Other("UNKNOWN".into()),
                    |t| t.logical(dialect),
                );
                logical::DataType::array_of(element)
            }
            TypeForm::Struct => {
                let mut fields = Vec::new();
                let mut pending: Option<String> = None;
                for child in self.0.children() {
                    if let Some(name) = Name::cast(child.clone()) {
                        pending = name.text();
                    } else if let Some(member) = DataType::cast(child) {
                        fields.push(logical::Field {
                            name: pending.take(),
                            data_type: member.logical(dialect),
                        });
                    }
                }
                logical::DataType::Struct(fields)
            }
        }
    }

    /// The numbers written in parentheses, such as `10` and `2` in `NUMERIC(10, 2)`.
    fn sizes(&self) -> impl Iterator<Item = u64> + use<> {
        self.0
            .children_with_tokens()
            .filter_map(SyntaxElement::into_token)
            .filter(|token| token.kind() == SyntaxKind::Number)
            .filter_map(|token| token.text().parse().ok())
    }

    /// The type name as written, for a type the catalog does not spell.
    fn spelling(&self) -> String {
        self.0.text().to_string().trim().to_ascii_uppercase()
    }
}
