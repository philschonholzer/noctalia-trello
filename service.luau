-- Service entry: Fetches tasks from Trello API and publishes to shared state
-- Runs in background, independent of widget/panel

local boardCache = {} -- Cache board IDs to avoid repeated lookups
local isFetching = false
local fetchStartedAt = 0 -- os.time() when the current fetch began
local FETCH_TIMEOUT_SECONDS = 15 -- give up and unlock after this many seconds

local CONFIG_PATH = "~/.config/noctalia/trello.json"
local ENV_PATH    = "~/.env"
local configNotified = false -- fire the missing-config notification only once

-- Read a key=value pair from ~/.env
local function readEnvFile(key)
  local raw = noctalia.readFile(ENV_PATH)
  if not raw then return nil end
  for line in (raw .. "\n"):gmatch("([^\n]*)\n") do
    -- skip comments and blank lines
    if not line:match("^%s*#") and line ~= "" then
      local k, v = line:match("^%s*([%w_]+)%s*=%s*(.-)%s*$")
      if k == key then
        -- strip optional surrounding quotes
        v = v:match('^"(.*)"$') or v:match("^'(.*)'$") or v
        return v
      end
    end
  end
  return nil
end

-- Read board configuration from ~/.config/noctalia/trello.json
local function loadConfig()
  if not noctalia.fileExists(CONFIG_PATH) then
    if not configNotified then
      configNotified = true
      noctalia.notifyError(
        "Trello: config not found",
        "Create ~/.config/noctalia/trello.json with a \"boards\" array.\n" ..
        "Also set TRELLO_API_KEY and TRELLO_TOKEN in ~/.env."
      )
    end
    noctalia.log("Trello: config file not found at " .. CONFIG_PATH)
    return nil
  end

  local raw = noctalia.readFile(CONFIG_PATH)
  if not raw then
    noctalia.log("Trello: failed to read " .. CONFIG_PATH)
    return nil
  end

  local cfg, err = noctalia.json.decode(raw)
  if not cfg then
    noctalia.log("Trello: failed to parse config JSON: " .. tostring(err))
    return nil
  end

  if not cfg.boards or #cfg.boards == 0 then
    noctalia.log("Trello: no boards defined in config")
    return nil
  end

  local result = {}
  for _, entry in ipairs(cfg.boards) do
    if entry.board and entry.board ~= "" and entry.list and entry.list ~= "" then
      table.insert(result, { name = entry.board, list_name = entry.list })
    end
  end

  noctalia.log("Trello: loaded " .. #result .. " board(s) from config")
  if #result == 0 then
    return nil
  end
  return result
end

-- Initialize and start the service
local function init()
  local apiKey   = readEnvFile("TRELLO_API_KEY")
  local apiToken = readEnvFile("TRELLO_TOKEN")
  local boardConfig = loadConfig()

  -- Validate configuration
  if not apiKey or apiKey == "" or not apiToken or apiToken == "" then
    noctalia.state.set("tasks", {})
    noctalia.state.set("error", noctalia.tr("error.no_credentials"))
    noctalia.log("Trello: TRELLO_API_KEY or TRELLO_TOKEN not set in environment")
    return false
  end

  if not boardConfig or #boardConfig == 0 then
    noctalia.state.set("tasks", {})
    noctalia.state.set("error", noctalia.tr("error.no_boards"))
    noctalia.log("Trello: no boards configured")
    return false
  end

  return true
end

-- Fetch current user info
local function fetchCurrentUser(callback)
  local apiKey   = readEnvFile("TRELLO_API_KEY")
  local apiToken = readEnvFile("TRELLO_TOKEN")
  
  local url = "https://api.trello.com/1/members/me?key=" .. 
              noctalia.string.urlEncode(apiKey) .. 
              "&token=" .. noctalia.string.urlEncode(apiToken)
  
  noctalia.http({
    url = url,
    method = "GET"
  }, function(response)
    if not response.ok then
      noctalia.log("Trello: Failed to fetch user info - status " .. tostring(response.status))
      callback(nil, "Failed to fetch user info")
      return
    end
    
    local user = noctalia.json.decode(response.body)
    if not user or not user.id then
      callback(nil, "Invalid user response")
      return
    end
    
    callback(user, nil)
  end)
end

-- Fetch all boards for the user
local function fetchBoards(callback)
  local apiKey   = readEnvFile("TRELLO_API_KEY")
  local apiToken = readEnvFile("TRELLO_TOKEN")
  
  local url = "https://api.trello.com/1/members/me/boards?key=" .. 
              noctalia.string.urlEncode(apiKey) .. 
              "&token=" .. noctalia.string.urlEncode(apiToken)
  
  noctalia.http({
    url = url,
    method = "GET"
  }, function(response)
    if not response.ok then
      noctalia.log("Trello: Failed to fetch boards - status " .. tostring(response.status))
      callback(nil, "Failed to fetch boards")
      return
    end
    
    local boards = noctalia.json.decode(response.body)
    if not boards then
      callback(nil, "Invalid JSON response")
      return
    end
    
    callback(boards, nil)
  end)
end

-- Find board ID by name
local function findBoardId(boardName, boards)
  for _, board in ipairs(boards) do
    if board.name == boardName then
      return board.id
    end
  end
  return nil
end

-- Fetch lists for a board
local function fetchLists(boardId, callback)
  local apiKey   = readEnvFile("TRELLO_API_KEY")
  local apiToken = readEnvFile("TRELLO_TOKEN")
  
  local url = "https://api.trello.com/1/boards/" .. boardId .. "/lists?filter=open&key=" .. 
              noctalia.string.urlEncode(apiKey) .. 
              "&token=" .. noctalia.string.urlEncode(apiToken)
  
  noctalia.log("Trello: HTTP GET lists for board " .. boardId)
  noctalia.http({
    url = url,
    method = "GET"
  }, function(response)
    if not response then
      noctalia.log("Trello: fetchLists boardId=" .. boardId .. " - response is nil (timeout or no callback?)")
      callback(nil, "No response")
      return
    end
    if not response.ok then
      noctalia.log("Trello: fetchLists boardId=" .. boardId .. " - HTTP " .. tostring(response.status) .. " body=" .. tostring(response.body):sub(1, 200))
      callback(nil, "Failed to fetch lists")
      return
    end
    
    local lists = noctalia.json.decode(response.body)
    if not lists then
      noctalia.log("Trello: fetchLists boardId=" .. boardId .. " - JSON decode failed, body=" .. tostring(response.body):sub(1, 200))
      callback(nil, "Invalid JSON response")
      return
    end
    
    callback(lists, nil)
  end)
end

-- Fetch cards from a list (only cards assigned to the current user)
local function fetchCards(listId, userId, callback)
  local apiKey   = readEnvFile("TRELLO_API_KEY")
  local apiToken = readEnvFile("TRELLO_TOKEN")
  
  -- Include members information in the response
  local url = "https://api.trello.com/1/lists/" .. listId .. "/cards?members=true&key=" .. 
              noctalia.string.urlEncode(apiKey) .. 
              "&token=" .. noctalia.string.urlEncode(apiToken)
  
  noctalia.http({
    url = url,
    method = "GET"
  }, function(response)
    if not response.ok then
      callback(nil, "Failed to fetch cards")
      return
    end
    
    local cards = noctalia.json.decode(response.body)
    if not cards then
      callback(nil, "Invalid JSON response")
      return
    end
    
    -- Filter cards to only include those assigned to the current user
    local filteredCards = {}
    for _, card in ipairs(cards) do
      if card.idMembers then
        for _, memberId in ipairs(card.idMembers) do
          if memberId == userId then
            table.insert(filteredCards, card)
            break
          end
        end
      end
    end
    
    callback(filteredCards, nil)
  end)
end

-- Main fetch logic
local function publishTasks(allTasks)
  noctalia.log("Trello: Publishing " .. #allTasks .. " task(s)")
  table.sort(allTasks, function(a, b)
    return a.boardOrder < b.boardOrder
  end)
  noctalia.state.set("tasks", allTasks)
  noctalia.state.set("error", nil)
  noctalia.state.set("lastUpdate", os.time())
  isFetching = false
  noctalia.state.set("loading", false)
end

local function fetchTasks()
  if isFetching then
    noctalia.log("Trello: Already fetching, skipping")
    return
  end
  
  if not init() then
    noctalia.state.set("loading", false)
    return
  end
  
  isFetching = true
  fetchStartedAt = os.time()
  noctalia.log("Trello: fetchTasks() started")
  local boardConfig = loadConfig()
  noctalia.log("Trello: fetchTasks() boardConfig count=" .. tostring(boardConfig and #boardConfig or 0))
  
  -- Step 1: Fetch current user info
  fetchCurrentUser(function(user, userErr)
    if userErr then
      noctalia.log("Trello: fetchCurrentUser failed: " .. tostring(userErr))
      noctalia.state.set("error", noctalia.tr("panel.error.network"))
      noctalia.state.set("tasks", {})
      isFetching = false
      noctalia.state.set("loading", false)
      return
    end
    
    local userId = user.id
    noctalia.log("Trello: Current user id=" .. tostring(userId))
    
    -- Step 2: Fetch all boards
    fetchBoards(function(boards, boardsErr)
      if boardsErr then
        noctalia.log("Trello: fetchBoards failed: " .. tostring(boardsErr))
        noctalia.state.set("error", noctalia.tr("panel.error.network"))
        noctalia.state.set("tasks", {})
        isFetching = false
        noctalia.state.set("loading", false)
        return
      end
      
      noctalia.log("Trello: Got " .. #boards .. " board(s) from Trello")
      
      -- Step 3: Process each configured board sequentially (one at a time)
      -- to avoid hitting the Noctalia HTTP runtime's concurrency limit.
      local allTasks = {}
      
      local function processBoard(boardIndex)
        if boardIndex > #boardConfig then
          -- All boards done
          publishTasks(allTasks)
          return
        end
        
        local boardInfo = boardConfig[boardIndex]
        local boardName = boardInfo.name
        local listName = boardInfo.list_name
        noctalia.log("Trello: [" .. boardIndex .. "/" .. #boardConfig .. "] Looking for board='" .. boardName .. "' list='" .. listName .. "'")
        local boardId = findBoardId(boardName, boards)
        
        if not boardId then
          local availableNames = {}
          for _, b in ipairs(boards) do table.insert(availableNames, "'" .. b.name .. "'") end
          noctalia.log("Trello: [" .. boardIndex .. "] Board '" .. boardName .. "' not found. Available: " .. table.concat(availableNames, ", "))
          processBoard(boardIndex + 1)
          return
        end
        
        noctalia.log("Trello: [" .. boardIndex .. "] Found board '" .. boardName .. "' id=" .. boardId .. ", fetching lists...")
        fetchLists(boardId, function(lists, listsErr)
          if listsErr then
            noctalia.log("Trello: [" .. boardIndex .. "] Failed to fetch lists for '" .. boardName .. "': " .. tostring(listsErr))
            processBoard(boardIndex + 1)
            return
          end
          
          noctalia.log("Trello: [" .. boardIndex .. "] Got " .. #lists .. " list(s) for board '" .. boardName .. "'")
          
          local targetList = nil
          local availableLists = {}
          for _, list in ipairs(lists) do
            table.insert(availableLists, "'" .. list.name .. "'")
            if list.name == listName then
              targetList = list
            end
          end
          
          if not targetList then
            noctalia.log("Trello: [" .. boardIndex .. "] List '" .. listName .. "' not found on board '" .. boardName .. "'. Available: " .. table.concat(availableLists, ", "))
            processBoard(boardIndex + 1)
            return
          end
          
          noctalia.log("Trello: [" .. boardIndex .. "] Found list '" .. listName .. "' id=" .. targetList.id .. ", fetching cards...")
          fetchCards(targetList.id, userId, function(cards, cardsErr)
            if cardsErr then
              noctalia.log("Trello: [" .. boardIndex .. "] Failed to fetch cards from '" .. boardName .. "': " .. tostring(cardsErr))
            else
              noctalia.log("Trello: [" .. boardIndex .. "] Got " .. #cards .. " card(s) assigned to me from '" .. boardName .. "/" .. listName .. "'")
              for _, card in ipairs(cards) do
                noctalia.log("Trello: [" .. boardIndex .. "]   card: '" .. tostring(card.name) .. "'")
                table.insert(allTasks, {
                  name = card.name,
                  board = boardName,
                  boardOrder = boardIndex,
                  url = card.shortUrl or card.url
                })
              end
            end
            processBoard(boardIndex + 1)
          end)
        end)
      end
      
      if #boardConfig == 0 then
        noctalia.log("Trello: No boards in config, publishing empty tasks")
        publishTasks(allTasks)
      else
        processBoard(1)
      end
    end)
  end)
end

-- Update function called periodically
function update()
  if isFetching then
    local elapsed = os.time() - fetchStartedAt
    if elapsed >= FETCH_TIMEOUT_SECONDS then
      noctalia.log("Trello: Fetch timed out after " .. elapsed .. "s (a board's HTTP callback never fired). Resetting.")
      isFetching = false
      noctalia.state.set("loading", false)
    end
  end
  fetchTasks()
end

-- Manual refresh function that can be triggered from the panel
function onManualRefresh()
  noctalia.log("Trello: Manual refresh triggered")
  fetchTasks()
end

-- Watch for manual refresh requests from the panel
noctalia.state.watch("manualRefresh", function(value)
  if value then
    noctalia.log("Trello: Manual refresh requested at " .. tostring(value))
    fetchTasks()
  end
end)

-- Handle configuration changes
function onConfigChanged()
  noctalia.log("Trello: Configuration changed, clearing cache and resetting fetch state")
  boardCache = {}
  isFetching = false
  noctalia.state.set("tasks", {})
  noctalia.state.set("error", nil)
  
  -- Update the interval with new config and fetch immediately
  local interval = noctalia.getConfig("refresh_interval")
  noctalia.setUpdateInterval(interval * 1000) -- Convert to milliseconds
  fetchTasks()
end

-- Initialize on first load
if not init() then
  -- If initialization fails, set a longer interval and wait
  noctalia.setUpdateInterval(30000)
else
  -- Set the update interval and start fetching
  local interval = noctalia.getConfig("refresh_interval")
  noctalia.setUpdateInterval(interval * 1000) -- Convert to milliseconds
  fetchTasks()
end
