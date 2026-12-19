// Tên và interface D-Bus của Islet. Hợp đồng đầy đủ: docs/design.md, mục "Giao diện D-Bus".

export const DAEMON_NAME = 'io.github.hotamago.Islet';
export const DAEMON_PATH = '/io/github/hotamago/Islet';

export const SHELL_NAME = 'io.github.hotamago.Islet.Shell';
export const SHELL_PATH = '/io/github/hotamago/Islet/Shell';

export const DaemonIface = `
<node>
  <interface name="io.github.hotamago.Islet1">
    <method name="Activate"/>
    <method name="Cancel"/>
    <method name="Respond">
      <arg type="s" name="request_id" direction="in"/>
      <arg type="s" name="choice" direction="in"/>
    </method>
    <method name="SubmitText">
      <arg type="s" name="text" direction="in"/>
    </method>
    <method name="StopSpeaking"/>
    <method name="SetMicPaused">
      <arg type="b" name="paused" direction="in"/>
    </method>
    <property name="State" type="s" access="read"/>
    <property name="MicPaused" type="b" access="read"/>
    <signal name="StateChanged">
      <arg type="s" name="state"/>
      <arg type="a{sv}" name="data"/>
    </signal>
    <signal name="Level">
      <arg type="d" name="level"/>
    </signal>
    <signal name="Transcript">
      <arg type="s" name="text"/>
      <arg type="b" name="final"/>
    </signal>
    <signal name="ReplyDelta">
      <arg type="s" name="text"/>
    </signal>
    <signal name="Speaking">
      <arg type="b" name="speaking"/>
    </signal>
    <signal name="MicPaused">
      <arg type="b" name="paused"/>
    </signal>
    <signal name="UpdateAvailable">
      <arg type="s" name="version"/>
      <arg type="s" name="url"/>
    </signal>
  </interface>
</node>`;

export const ShellIface = `
<node>
  <interface name="io.github.hotamago.Islet.Shell1">
    <method name="Run">
      <arg type="s" name="action" direction="in"/>
      <arg type="a{sv}" name="args" direction="in"/>
      <arg type="a{sv}" name="result" direction="out"/>
    </method>
    <method name="ListApps">
      <arg type="a(ss)" name="apps" direction="out"/>
    </method>
  </interface>
</node>`;

export const ERROR_ACCESS_DENIED = 'org.freedesktop.DBus.Error.AccessDenied';
export const ERROR_UNKNOWN_ACTION = 'io.github.hotamago.Islet.Shell.Error.UnknownAction';
export const ERROR_FAILED = 'io.github.hotamago.Islet.Shell.Error.Failed';
