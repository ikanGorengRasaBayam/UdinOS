// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Udin OS Contributors

#![no_std]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Clear,
    Memory,
    Uptime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    UnknownCommand,
    UnexpectedArguments,
}

pub fn parse_command(input: &str) -> Result<Option<Command>, ParseError> {
    let mut words = input.split_ascii_whitespace();
    let Some(name) = words.next() else {
        return Ok(None);
    };
    let command = match name {
        "help" => Command::Help,
        "clear" => Command::Clear,
        "mem" => Command::Memory,
        "uptime" => Command::Uptime,
        _ => return Err(ParseError::UnknownCommand),
    };
    if words.next().is_some() {
        return Err(ParseError::UnexpectedArguments);
    }
    Ok(Some(command))
}

#[cfg(test)]
mod tests {
    use super::{parse_command, Command, ParseError};

    #[test]
    fn parses_builtins_with_optional_surrounding_whitespace() {
        assert_eq!(parse_command("help"), Ok(Some(Command::Help)));
        assert_eq!(parse_command("  clear\t"), Ok(Some(Command::Clear)));
        assert_eq!(parse_command("mem"), Ok(Some(Command::Memory)));
        assert_eq!(parse_command("uptime"), Ok(Some(Command::Uptime)));
    }

    #[test]
    fn treats_blank_input_as_no_command() {
        assert_eq!(parse_command(" \t "), Ok(None));
    }

    #[test]
    fn rejects_unknown_commands_and_arguments() {
        assert_eq!(parse_command("reboot"), Err(ParseError::UnknownCommand));
        assert_eq!(
            parse_command("mem extra"),
            Err(ParseError::UnexpectedArguments)
        );
        assert_eq!(
            parse_command("uptime extra"),
            Err(ParseError::UnexpectedArguments)
        );
        assert_eq!(
            parse_command("help clear"),
            Err(ParseError::UnexpectedArguments)
        );
    }
}
