object TracePanel: TTracePanel
  Left = 120
  Top = 140
  Caption = 'Trace | AD22'
  ClientHeight = 65
  ClientWidth = 266
  FormStyle = fsStayOnTop
  OnClose = TracePanelClose
  object StateLabel: TLabel
    Left = 14
    Top = 22
    Width = 230
    Height = 16
    Caption = 'Listening - close to disconnect'
  end
  object PollTimer: TTimer
    Enabled = False
    Interval = 220
    OnTimer = PollTimerTimer
    Left = 215
    Top = 14
  end
end
