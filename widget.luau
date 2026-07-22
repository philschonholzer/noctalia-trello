-- Widget entry: Bar widget showing Trello task count
-- Displays a glyph and task count, opens panel on click

local taskCount = 0

-- Update widget display
local function render()
  local tasks = noctalia.state.get("tasks") or {}
  local error = noctalia.state.get("error")
  
  taskCount = #tasks
  
  -- Set glyph
  barWidget.setGlyph("checklist")
  
  -- Set text based on state
  if error then
    barWidget.setText("!")
    barWidget.setTooltip(error)
    barWidget.setColor("error")
  elseif taskCount == 0 then
    barWidget.setText("0")
    barWidget.setTooltip(noctalia.tr("widget.tooltip.empty"))
    barWidget.setColor("on_surface_variant")
  else
    barWidget.setText(tostring(taskCount))
    local tooltip = noctalia.tr("widget.tooltip", { count = tostring(taskCount) })
    barWidget.setTooltip(tooltip)
    barWidget.setColor("primary")
  end
end

-- Called periodically
function update()
  noctalia.setUpdateInterval(5000) -- Check state every 5 seconds
  render()
end

-- Watch for state changes from service
noctalia.state.watch("tasks", function(value)
  render()
end)

noctalia.state.watch("error", function(value)
  render()
end)

-- Open panel when clicked
function onClick()
  noctalia.togglePanel("philip/trello:tasks")
end

-- Initial render
render()
