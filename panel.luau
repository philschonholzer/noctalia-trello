-- Panel entry: Displays scrollable list of Trello tasks
-- Shows tasks grouped by board, click to open in webapp-trello

-- Store hovered task index
local hoveredTask = nil

-- Per-row callbacks need distinct global names; the reconciler dispatches
-- callbacks by name only. getfenv() is the script environment lua_getglobal
-- reads from, so assigning into it defines the callback the host will find.
local env = getfenv()
local function rowCallback(prefix, index, fn)
  local name = prefix .. "_" .. index
  noctalia.log("Trello Panel: Registering callback " .. name)
  env[name] = fn
  return name
end

-- Format time elapsed since last update
local function formatTimeAgo(timestamp)
  if not timestamp then
    return ""
  end
  
  local now = os.time()
  local diff = now - timestamp
  
  if diff < 10 then
    return noctalia.tr("time.just_now")
  elseif diff < 60 then
    return noctalia.tr("time.seconds_ago", { count = tostring(diff) })
  elseif diff < 3600 then
    local mins = math.floor(diff / 60)
    return noctalia.tr("time.minutes_ago", { count = tostring(mins) })
  elseif diff < 86400 then
    local hours = math.floor(diff / 3600)
    return noctalia.tr("time.hours_ago", { count = tostring(hours) })
  else
    local days = math.floor(diff / 86400)
    return noctalia.tr("time.days_ago", { count = tostring(days) })
  end
end

-- Open a task URL
local function openTask(url)
  if noctalia.commandExists("webapp-trello") then
    noctalia.runAsync("webapp-trello " .. url)
    noctalia.log("Trello: Opening task - " .. url)
  else
    -- Fallback to default browser
    noctalia.runAsync("xdg-open " .. url)
    noctalia.log("Trello: webapp-trello not found, using xdg-open")
  end
end

-- Render the panel UI
local function render()
  local tasks = noctalia.state.get("tasks") or {}
  local error = noctalia.state.get("error")
  local lastUpdate = noctalia.state.get("lastUpdate")
  local loading = noctalia.state.get("loading")
  
  -- Build task rows
  local taskRows = {}
  
  if error then
    -- Show error state
    table.insert(taskRows, ui.column({ 
      gap = 12, 
      align = "center", 
      padding = 40 
    }, {
      ui.glyph({ name = "alert-circle", size = 48, color = "error" }),
      ui.label({ 
        text = noctalia.tr("panel.error"), 
        fontSize = 16, 
        fontWeight = "bold",
        color = "error"
      }),
      ui.label({ 
        text = error, 
        fontSize = 13,
        color = "on_surface_variant",
        textAlign = "center",
        maxWidth = 300
      })
    }))
  elseif #tasks == 0 then
    -- Show empty state
    table.insert(taskRows, ui.column({ 
      gap = 12, 
      align = "center", 
      padding = 40 
    }, {
      ui.glyph({ name = "checklist", size = 48, color = "on_surface_variant" }),
      ui.label({ 
        text = noctalia.tr("panel.empty"), 
        fontSize = 16, 
        fontWeight = "bold"
      }),
      ui.label({ 
        text = noctalia.tr("panel.empty.description"), 
        fontSize = 13,
        color = "on_surface_variant",
        textAlign = "center",
        maxWidth = 300
      })
    }))
  else
    -- Group tasks by board while preserving order
    local tasksByBoard = {}
    local boardOrder = {}  -- Track the order in which boards first appear
    local taskIndex = 0
    
    for _, task in ipairs(tasks) do
      if not tasksByBoard[task.board] then
        tasksByBoard[task.board] = {}
        table.insert(boardOrder, task.board)  -- Remember the order
      end
      taskIndex = taskIndex + 1
      table.insert(tasksByBoard[task.board], {
        name = task.name,
        url = task.url,
        index = taskIndex
      })
    end
    
    -- Render tasks grouped by board in the order they were configured
    for _, boardName in ipairs(boardOrder) do
      local boardTasks = tasksByBoard[boardName]
      
      -- Board header
      table.insert(taskRows, ui.label({ 
        text = boardName,
        fontSize = 12,
        fontWeight = "bold",
        color = "on_surface_variant",
      }))
      
      -- Tasks in this board
      for _, task in ipairs(boardTasks) do
        local taskKey = tostring(task.index)
        
        -- Task row with open button
        table.insert(taskRows, ui.row({
          key = taskKey,
          gap = 10,
          align = "center",
        }, {
          ui.glyph({ 
            name = "checkbox", 
            size = 20, 
            color = "on_surface_variant" 
          }),
          ui.label({ 
            text = task.name,
            fontSize = 14,
            fontWeight = "medium",
            color = "on_surface",
            flexGrow = 1
          }),
          ui.button({
            glyph = "external-link",
            glyphSize = 18,
            variant = "ghost",
            tooltip = "Open in Trello",
            onClick = rowCallback("taskClick", task.index, function()
              noctalia.log("Trello Panel: Task clicked - " .. task.name .. " - " .. task.url)
              openTask(task.url)
              panel.close()
            end)
          })
        }))
      end
      
      -- Add spacing between boards
      table.insert(taskRows, ui.box({ height = 8, fill = "surface" }))
    end
  end
  
  -- Main panel layout
  panel.render(ui.column({ gap = 0, height = 600 }, {
    -- Header
    ui.row({ 
      gap = 12, 
      align = "center", 
      justify = "space_between",
      padding = 8,
      border = "outline_variant",
      borderWidth = 1
    }, {
      ui.label({ 
        text = noctalia.tr("panel.title"), 
        fontSize = 18, 
        fontWeight = "bold",
        flexGrow = 1
      }),
      ui.button({ 
        glyph = "x", 
        glyphSize = 18,
        variant = "ghost",
        onClick = "onCloseClick" 
      })
    }),
    
    -- Task list (scrollable)
    ui.scroll({ 
      paddingV = 4,
      paddingH = 16,
      flexGrow = 1,
      fill = "surface"
    }, taskRows),
    
    -- Footer with last update time and loading indicator
    ui.row({ 
      gap = 12, 
      align = "center",
      justify = "space_between",
      border = "outline_variant",
      paddingV = 4,
      borderWidth = 1,
      fill = "surface_variant/0.3"
    }, {
      ui.row({ gap = 4, align = "center", flexGrow = 1 }, {
        ui.label({ 
          text = lastUpdate and noctalia.tr("panel.last_update", { time = formatTimeAgo(lastUpdate) }) or "",
          fontSize = 12,
          color = "on_surface_variant"
        }),
        loading and ui.glyph({ name = "refresh", size = 12, color = "primary" }) or nil,
      }),
      ui.button({ 
        glyph = "refresh",
        glyphSize = 16,
        variant = "ghost",
        controlSize = "sm",
        tooltip = noctalia.tr("panel.refresh"),
        onClick = "onRefreshClick"
      })
    }), 
    ui.row({minHeight = 16})
  }))
end

-- Called when panel opens
function onOpen(context)
  noctalia.log("Trello Panel: onOpen called")
  hoveredTask = nil
  noctalia.state.set("loading", true)
  noctalia.state.set("manualRefresh", os.time())
  render()
end

-- Handle hover state changes
function onTaskHover(state, key)
  noctalia.log("Trello Panel: onTaskHover called - state=" .. tostring(state) .. ", key=" .. tostring(key))
  if state == "true" then
    hoveredTask = key
  else
    hoveredTask = nil
  end
  render()
end

-- Close button handler
function onCloseClick()
  panel.close()
end

-- Refresh button handler  
function onRefreshClick()
  -- Trigger a manual refresh in the service
  noctalia.log("Trello Panel: Refresh button clicked")
  -- We need to trigger the service to fetch new data
  -- The service listens to a state change to trigger refresh
  noctalia.state.set("manualRefresh", os.time())
end

-- Watch for state changes
noctalia.state.watch("tasks", function(value)
  render()
end)

noctalia.state.watch("error", function(value)
  render()
end)

noctalia.state.watch("lastUpdate", function(value)
  render()
end)

noctalia.state.watch("loading", function(value)
  render()
end)

-- Set update interval for time display
panel.setWantsSecondTicks(true)

function update()
  -- Re-render every minute to update "time ago" display
  render()
end
