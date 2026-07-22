-- Service entry: Fetches tasks from Trello API and publishes to shared state
-- Runs in background, independent of widget/panel

local boardCache = {} -- Cache board IDs to avoid repeated lookups
local isFetching = false

-- Initialize and start the service
local function init()
  local apiKey = noctalia.getConfig("api_key")
  local apiToken = noctalia.getConfig("api_token")
  local boardNames = noctalia.getConfig("board_names")
  
  -- Validate configuration
  if not apiKey or apiKey == "" or not apiToken or apiToken == "" then
    noctalia.state.set("tasks", {})
    noctalia.state.set("error", noctalia.tr("error.no_credentials"))
    noctalia.log("Trello: API credentials not configured")
    return false
  end
  
  if not boardNames or #boardNames == 0 then
    noctalia.state.set("tasks", {})
    noctalia.state.set("error", noctalia.tr("error.no_boards"))
    noctalia.log("Trello: No boards configured")
    return false
  end
  
  return true
end

-- Fetch current user info
local function fetchCurrentUser(callback)
  local apiKey = noctalia.getConfig("api_key")
  local apiToken = noctalia.getConfig("api_token")
  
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
  local apiKey = noctalia.getConfig("api_key")
  local apiToken = noctalia.getConfig("api_token")
  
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
  local apiKey = noctalia.getConfig("api_key")
  local apiToken = noctalia.getConfig("api_token")
  
  local url = "https://api.trello.com/1/boards/" .. boardId .. "/lists?key=" .. 
              noctalia.string.urlEncode(apiKey) .. 
              "&token=" .. noctalia.string.urlEncode(apiToken)
  
  noctalia.http({
    url = url,
    method = "GET"
  }, function(response)
    if not response.ok then
      callback(nil, "Failed to fetch lists")
      return
    end
    
    local lists = noctalia.json.decode(response.body)
    if not lists then
      callback(nil, "Invalid JSON response")
      return
    end
    
    callback(lists, nil)
  end)
end

-- Fetch cards from a list (only cards assigned to the current user)
local function fetchCards(listId, userId, callback)
  local apiKey = noctalia.getConfig("api_key")
  local apiToken = noctalia.getConfig("api_token")
  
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
local function fetchTasks()
  if isFetching then
    noctalia.log("Trello: Already fetching, skipping")
    return
  end
  
  if not init() then
    return
  end
  
  isFetching = true
  local boardNames = noctalia.getConfig("board_names")
  local listName = noctalia.getConfig("list_name")
  
  -- Step 1: Fetch current user info
  fetchCurrentUser(function(user, err)
    if err then
      noctalia.state.set("error", noctalia.tr("panel.error.network"))
      noctalia.state.set("tasks", {})
      isFetching = false
      return
    end
    
    local userId = user.id
    
    -- Step 2: Fetch all boards
    fetchBoards(function(boards, err)
      if err then
        noctalia.state.set("error", noctalia.tr("panel.error.network"))
        noctalia.state.set("tasks", {})
        isFetching = false
        return
      end
      
      -- Step 3: Process each configured board
      local allTasks = {}
      local remainingBoards = #boardNames
      
      for _, boardName in ipairs(boardNames) do
        local boardId = findBoardId(boardName, boards)
        
        if not boardId then
          noctalia.log("Trello: Board not found - " .. boardName)
          remainingBoards = remainingBoards - 1
          
          if remainingBoards == 0 then
            -- All boards processed
            noctalia.state.set("tasks", allTasks)
            noctalia.state.set("error", nil)
            noctalia.state.set("lastUpdate", os.time())
            isFetching = false
          end
        else
          -- Step 4: Fetch lists for this board
          fetchLists(boardId, function(lists, err)
            if err then
              noctalia.log("Trello: Failed to fetch lists for " .. boardName)
              remainingBoards = remainingBoards - 1
              
              if remainingBoards == 0 then
                noctalia.state.set("tasks", allTasks)
                noctalia.state.set("error", nil)
                noctalia.state.set("lastUpdate", os.time())
                isFetching = false
              end
              return
            end
            
            -- Step 5: Find the target list
            local targetList = nil
            for _, list in ipairs(lists) do
              if list.name == listName then
                targetList = list
                break
              end
            end
            
            if not targetList then
              noctalia.log("Trello: List '" .. listName .. "' not found on board " .. boardName)
              remainingBoards = remainingBoards - 1
              
              if remainingBoards == 0 then
                noctalia.state.set("tasks", allTasks)
                noctalia.state.set("error", nil)
                noctalia.state.set("lastUpdate", os.time())
                isFetching = false
              end
              return
            end
            
            -- Step 6: Fetch cards from the list (filtered by user)
            fetchCards(targetList.id, userId, function(cards, err)
              if err then
                noctalia.log("Trello: Failed to fetch cards from " .. boardName)
              else
                -- Add cards to results
                for _, card in ipairs(cards) do
                  table.insert(allTasks, {
                    name = card.name,
                    board = boardName,
                    url = card.shortUrl or card.url
                  })
                end
              end
              
              remainingBoards = remainingBoards - 1
              
              -- Check if all boards are processed
              if remainingBoards == 0 then
                noctalia.state.set("tasks", allTasks)
                noctalia.state.set("error", nil)
                noctalia.state.set("lastUpdate", os.time())
                isFetching = false
              end
            end)
          end)
        end
      end
    end)
  end)
end

-- Update function called periodically
function update()
  local interval = noctalia.getConfig("refresh_interval")
  noctalia.setUpdateInterval(interval * 1000) -- Convert to milliseconds
  
  fetchTasks()
end

-- Handle configuration changes
function onConfigChanged()
  noctalia.log("Trello: Configuration changed, clearing cache")
  boardCache = {}
  noctalia.state.set("tasks", {})
  noctalia.state.set("error", nil)
  
  -- Fetch immediately with new config
  fetchTasks()
end

-- Initialize on first load
if not init() then
  -- If initialization fails, set a longer interval and wait
  noctalia.setUpdateInterval(30000)
else
  -- Start fetching immediately
  fetchTasks()
end
