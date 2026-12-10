return {
    { name = "sound", title = "Default alert sound", type = "dropdown", default = "alarm",
      options = {
          { title = "Alarm Clock", value = "alarm" },
          { title = "Bell", value = "bell" },
          { title = "Complete", value = "complete" },
          { title = "Message", value = "message" },
          { title = "Phone", value = "phone" },
          { title = "None (notification only)", value = "none" },
      } },
    { name = "ring", title = "Ring continuously", type = "checkbox", default = false,
      label = "Repeat the sound until the timer is dismissed" },
}
