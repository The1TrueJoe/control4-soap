//! The `<devicecommand>` payload: a command and its parameters for one driver, agent or proxy.
//!
//! It travels as the `data` of `SendToDevice` / `SendToDeviceAsync`, as the `cmdcond` of a
//! programming line (`AddCodeItem`), and inside `OnDataToUI` events a driver sends back:
//!
//! ```text
//! <devicecommand owneridtype="" owneriditem="-1"><command>SET_LEVEL</command><params>
//!   <param><name>LEVEL</name><value type="INTEGER"><static>75</static></value></param>
//! </params></devicecommand>
//! ```
//!
//! [`DeviceCommand`] builds that byte-exact and reads it back. [`is_read_command`] and
//! [`reply_failure`] are the conventions around it: which commands only read, and how an agent
//! says no. Building the `SendToDevice` [`Call`](crate::soap::Call) around it is the caller's.

use crate::xml::escape;

/// One parameter: a name, a value type (`STRING`, `INTEGER`, `XML`, …) and the value as text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    pub r#type: String,
    pub value: String,
}

/// A `<devicecommand>`. [`DeviceCommand::new`] is the form drivers and agents take;
/// [`DeviceCommand::bare`] the one programming's control-flow lines store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceCommand {
    pub command: String,
    pub params: Vec<Param>,
    owner: bool,
}

impl DeviceCommand {
    /// `<devicecommand owneridtype="" owneriditem="-1">`, always with a `<params>` list (empty
    /// when there are none): what Composer sends a driver, agent or proxy.
    pub fn new(command: impl Into<String>) -> Self {
        Self { command: command.into(), params: Vec::new(), owner: true }
    }

    /// `<devicecommand>` with no owner attributes, and no `<params>` when there are none: how
    /// programming stores Delay (`DELAY`), Stop (`RETURN`) and Break (`BREAK`).
    pub fn bare(command: impl Into<String>) -> Self {
        Self { command: command.into(), params: Vec::new(), owner: false }
    }

    /// Adds a parameter. Values are text, so an XML value (type `XML`) travels escaped.
    pub fn param(mut self, name: impl Into<String>, r#type: impl Into<String>, value: impl Into<String>) -> Self {
        self.params.push(Param { name: name.into(), r#type: r#type.into(), value: value.into() });
        self
    }

    /// Adds several `(name, type, value)` parameters, in order.
    pub fn params<N, T, V>(mut self, params: impl IntoIterator<Item = (N, T, V)>) -> Self
    where
        N: Into<String>,
        T: Into<String>,
        V: Into<String>,
    {
        self.params.extend(params.into_iter().map(|(n, t, v)| Param {
            name: n.into(),
            r#type: t.into(),
            value: v.into(),
        }));
        self
    }

    /// The value of the first parameter named `name`.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.params.iter().find(|p| p.name == name).map(|p| p.value.as_str())
    }

    pub fn encode(&self) -> String {
        let mut s = String::from("<devicecommand");
        if self.owner {
            s.push_str(r#" owneridtype="" owneriditem="-1""#);
        }
        s.push_str(&format!("><command>{}</command>", escape(&self.command)));
        if self.owner || !self.params.is_empty() {
            s.push_str("<params>");
            for p in &self.params {
                s.push_str(&format!(
                    r#"<param><name>{}</name><value type="{}"><static>{}</static></value></param>"#,
                    escape(&p.name),
                    escape(&p.r#type),
                    escape(&p.value)
                ));
            }
            s.push_str("</params>");
        }
        s.push_str("</devicecommand>");
        s
    }

    /// Reads a `<devicecommand>` element. The command is trimmed; a parameter without a
    /// `<name>` is skipped. A value is the text of `<value><static>` or, failing that, of
    /// `<value>` itself, as received (not trimmed); a value with no `type` reads as `STRING`.
    pub fn from_node(node: roxmltree::Node<'_, '_>) -> Option<Self> {
        if !node.has_tag_name("devicecommand") {
            return None;
        }
        let command = crate::xml::child_text(node, "command")?.to_string();
        let params = crate::xml::child(node, "params")
            .into_iter()
            .flat_map(|list| list.children().filter(|c| c.has_tag_name("param")))
            .filter_map(|p| {
                let name = crate::xml::child_text(p, "name")?.to_string();
                let value = crate::xml::child(p, "value");
                Some(Param {
                    name,
                    r#type: value.and_then(|v| v.attribute("type")).unwrap_or("STRING").to_string(),
                    value: value
                        .map(|v| {
                            crate::xml::child(v, "static")
                                .and_then(|s| s.text())
                                .or_else(|| v.text())
                                .unwrap_or_default()
                        })
                        .unwrap_or_default()
                        .to_string(),
                })
            })
            .collect();
        Some(Self { command, params, owner: node.attribute("owneriditem").is_some() })
    }

    /// The first `<devicecommand>` anywhere in `xml` (an event, a reply or a `cmdcond`).
    pub fn find(xml: &str) -> Option<Self> {
        let doc = roxmltree::Document::parse(xml).ok()?;
        doc.descendants().find(|n| n.has_tag_name("devicecommand")).and_then(Self::from_node)
    }
}

impl std::fmt::Display for DeviceCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.encode())
    }
}

/// So a command can go straight into [`Call::xml`](crate::soap::Call::xml).
impl From<DeviceCommand> for String {
    fn from(c: DeviceCommand) -> Self {
        c.encode()
    }
}

/// Whether a command only reads (`GET_…`, `IS_…`): what a client may send without asking.
/// The Timer agent names its list read `GetTimers`, without the underscore.
pub fn is_read_command(command: &str) -> bool {
    let c = command.to_ascii_uppercase();
    c.starts_with("GET_") || c.starts_with("IS_") || c == "GETTIMERS"
}

/// The reason an agent gave for refusing a command, if it did. Agents answer `<success/>`,
/// `<failure>why</failure>` (Advanced Lighting) or `<fail>why</fail>` (Announcements); an
/// empty `<failure/>` beside a `<success>` (`ADD_MEMBERS`) is not a refusal.
pub fn reply_failure(xml: &str) -> Option<String> {
    let doc = roxmltree::Document::parse(xml).ok()?;
    let n = doc.descendants().find(|n| (n.has_tag_name("failure") || n.has_tag_name("fail")) && n.has_children())?;
    let why: Vec<&str> = n
        .descendants()
        .filter(|t| t.is_text())
        .filter_map(|t| t.text())
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect();
    (!why.is_empty()).then(|| why.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_what_composer_sends() {
        // A camera proxy setting, as Composer sends it.
        assert_eq!(
            DeviceCommand::new("SET_HTTP_PORT").param("PORT", "STRING", "80").encode(),
            r#"<devicecommand owneridtype="" owneriditem="-1"><command>SET_HTTP_PORT</command><params><param><name>PORT</name><value type="STRING"><static>80</static></value></param></params></devicecommand>"#
        );
        // No parameters still sends an empty list.
        assert_eq!(
            DeviceCommand::new("GET_DEVICES_STATUS").to_string(),
            r#"<devicecommand owneridtype="" owneriditem="-1"><command>GET_DEVICES_STATUS</command><params></params></devicecommand>"#
        );
    }

    #[test]
    fn values_are_escaped_text() {
        let c = DeviceCommand::new("ADD_ENTRY").params([("ENTRY_XML", "XML", "<entry a=\"1\">&</entry>")]);
        assert_eq!(
            String::from(c),
            r#"<devicecommand owneridtype="" owneriditem="-1"><command>ADD_ENTRY</command><params><param><name>ENTRY_XML</name><value type="XML"><static>&lt;entry a=&quot;1&quot;&gt;&amp;&lt;/entry&gt;</static></value></param></params></devicecommand>"#
        );
    }

    #[test]
    fn bare_lines_as_programming_stores_them() {
        assert_eq!(DeviceCommand::bare("RETURN").encode(), "<devicecommand><command>RETURN</command></devicecommand>");
        assert_eq!(
            DeviceCommand::bare("DELAY").param("time", "INT", "1500").encode(),
            r#"<devicecommand><command>DELAY</command><params><param><name>time</name><value type="INT"><static>1500</static></value></param></params></devicecommand>"#
        );
    }

    #[test]
    fn reads_back_what_it_builds() {
        for c in [
            DeviceCommand::new("SET_DEVICE_HIDDEN_STATE").param("PROXY_GROUP", "STRING", "Watch").param(
                "IS_HIDDEN",
                "BOOL",
                "True",
            ),
            DeviceCommand::new("GET_DEVICES_STATUS"),
            DeviceCommand::bare("BREAK"),
            DeviceCommand::bare("DELAY").param("time", "INT", "60000"),
        ] {
            assert_eq!(DeviceCommand::find(&c.encode()), Some(c));
        }
    }

    #[test]
    fn reads_an_event_payload() {
        // An OnDataToUI event: escaped text in <static>, and a bare <value> without one.
        let raw = r#"<c4soap async="1" name="OnDataToUI" result="0"><param name="iddevice" type="ulong">483</param><param name="data" type="xml"><devicecommand><command> LUA_OUTPUT </command><params><param><name>Text</name><value type="XML"><static>[DLS] hi &amp; bye</static></value></param><param><name>n</name><value> 7 </value></param><param><value>no name</value></param></params></devicecommand></param></c4soap>"#;
        let c = DeviceCommand::find(raw).unwrap();
        assert_eq!(c.command, "LUA_OUTPUT");
        assert_eq!(c.get("Text"), Some("[DLS] hi & bye"));
        assert_eq!(c.params[1], Param { name: "n".into(), r#type: "STRING".into(), value: " 7 ".into() });
        assert_eq!(c.params.len(), 2);
        assert_eq!(DeviceCommand::find("<success/>"), None);
    }

    #[test]
    fn read_gate_allows_gets_and_refuses_mutations() {
        assert!(is_read_command("GET_AUDIO_MEDIA"));
        assert!(is_read_command("is_muted"));
        assert!(is_read_command("GetTimers"));
        assert!(!is_read_command("SELECT_AUDIO_DEVICE"));
        assert!(!is_read_command("SET_VOLUME_LEVEL"));
    }

    #[test]
    fn agent_refusals_are_read() {
        assert_eq!(reply_failure("<failure>Name in use</failure>").as_deref(), Some("Name in use"));
        assert_eq!(
            reply_failure("<added_members><success><MEMBER_ID>1</MEMBER_ID></success><failure/></added_members>"),
            None
        );
        assert_eq!(
            reply_failure("<added_members><success/><failure><MEMBER_ID>14</MEMBER_ID></failure></added_members>")
                .as_deref(),
            Some("14")
        );
        assert_eq!(reply_failure("<fail>No such announcement</fail>").as_deref(), Some("No such announcement"));
        assert_eq!(reply_failure("<success/>"), None);
    }
}
