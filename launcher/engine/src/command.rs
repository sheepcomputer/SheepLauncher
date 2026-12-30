use std::collections::BTreeMap;

pub(crate) fn split_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else if ch == '\\' && chars.peek().is_some_and(|&next| next == q || next == '\\') {
                current.push(chars.next().unwrap());
            } else {
                current.push(ch);
            }
        } else if matches!(ch, '\'' | '"') {
            quote = Some(ch);
        } else if ch.is_whitespace() {
            if !current.is_empty() {
                args.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

fn tokens(input: &str, variables: &BTreeMap<String, String>, profile: bool) -> String {
    let mut result = String::new();
    let mut rest = input;
    while let Some((before, after)) = rest.split_once('$') {
        result.push_str(before);
        let (key, tail) = if let Some(s) = after.strip_prefix('{') {
            if let Some((key, tail)) = s.split_once('}') {
                (key, tail)
            } else {
                result.push('$');
                result.push_str(after);
                return result;
            }
        } else if profile {
            result.push('$');
            rest = after;
            continue;
        } else {
            let end = after
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(after.len());
            if end == 0 && !after.is_empty() {
                let (literal, next) = after.split_at(after.chars().next().unwrap().len_utf8());
                result.push('$');
                result.push_str(literal);
                rest = next;
                continue;
            }
            after.split_at(end)
        };
        if let Some(value) = variables.get(key).filter(|s| !s.is_empty()) {
            result.push_str(value);
        } else if !profile {
            result.push_str(&rest[before.len()..rest.len() - tail.len()]);
        }
        rest = tail;
    }
    result.push_str(rest);
    result
}

pub(crate) fn profile_tokens(input: &str, variables: &BTreeMap<String, String>) -> String {
    tokens(input, variables, true)
}

pub(crate) fn arguments<'a>(
    input: &str,
    variables: &'a BTreeMap<String, String>,
) -> impl Iterator<Item = String> + 'a {
    split_args(input)
        .into_iter()
        .map(|arg| tokens(&arg, variables, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_tool_expansion_respects_variable_boundaries_and_does_not_reparse_paths() {
        let path = "Wool Worlds/$WORLD_PATH";
        let vars = BTreeMap::from([("WORLD_PATH".into(), path.into())]);
        let args: Vec<_> = arguments(
            r#""fixture tool" $WORLD_PATH "${WORLD_PATH}:$WORLD_PATH" $WORLD_PATH_SUFFIX ${OTHER} $$WORLD_PATH"#,
            &vars,
        ).collect();
        assert_eq!(
            args,
            [
                "fixture tool",
                path,
                &format!("{path}:{path}"),
                "$WORLD_PATH_SUFFIX",
                "${OTHER}",
                "$$WORLD_PATH"
            ]
        );
    }

    #[test]
    fn command_and_profile_expansion_have_separate_rules_for_unknown_and_bare_names() {
        let vars = BTreeMap::from([("INST_NAME".into(), "Sheep".into())]);
        let arg = "$INST_NAME:${INST_NAME}:${unknown}";
        assert_eq!(
            arguments(arg, &vars).next().unwrap(),
            "Sheep:Sheep:${unknown}"
        );
        assert_eq!(profile_tokens(arg, &vars), "$INST_NAME:Sheep:");
    }
}
