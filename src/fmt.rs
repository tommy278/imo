use crate::session::DebugSession;

/// Pretty printer with cache to lazily evaluate values
pub trait PrettyPrint {
    /// Pretty printer to specified target
    fn pretty_print(
        &self,
        out: &mut dyn std::io::Write,
        session: &DebugSession,
    ) -> std::io::Result<()>;

    fn to_pretty_string(&self, session: &DebugSession) -> std::io::Result<String> {
        let mut buffer = Vec::new();
        self.pretty_print(&mut buffer, session);
        Ok(String::from_utf8_lossy(&buffer).into_owned())
    }
}
