// Linux platform layer: the Wayland clipboard (wl_data_device).
//
// Included by linux_5ed_wayland.cpp. Reading: when another client sets the clipboard,
// the compositor sends an offer. The text is read from a pipe that is watched in the
// epoll loop, so a slow client never blocks the editor. Writing: when 5ed has the
// clipboard, another client asks for the text through a pipe; the text is written as the
// pipe takes it. Both pipes call window_handle_events when ready.

#define WAYLAND_CLIPBOARD_LIMIT (Million(64))

////////////////////////////////
// Reading

internal void
wayland_clipboard_abort_read(void){
    if (wlvars.read_fd >= 0){
        linux_window_unwatch_fd(wlvars.read_fd);
        close(wlvars.read_fd);
        wlvars.read_fd = -1;
    }
    free(wlvars.read_buf);
    wlvars.read_buf = 0;
    wlvars.read_size = 0;
    wlvars.read_cap = 0;
}

// The data of the read is complete: it is the new clipboard contents, unless it is the
// text 5ed already has (our own offer coming back, or a copy of the same text).
internal void
wayland_clipboard_finish_read(void){
    String_Const_u8 text = SCu8((u8*)wlvars.read_buf, wlvars.read_size);
    if (text.size > 0 && !string_match(text, linuxvars.clipboard_contents)){
        linalloc_clear(&linuxvars.clipboard_arena);
        linuxvars.clipboard_contents = push_string_copy(&linuxvars.clipboard_arena, text);
        linuxvars.received_new_clipboard = true;
        linux_schedule_step();
    }
    wayland_clipboard_abort_read();
}

internal void
wayland_clipboard_service_read(void){
    if (wlvars.read_fd < 0){
        return;
    }
    for (;;){
        if (wlvars.read_cap - wlvars.read_size < 4096){
            size_t cap = (wlvars.read_cap == 0)?65536:wlvars.read_cap*2;
            char* buf = (char*)realloc(wlvars.read_buf, cap);
            if (buf == 0){
                wayland_clipboard_abort_read();
                return;
            }
            wlvars.read_buf = buf;
            wlvars.read_cap = cap;
        }
        ssize_t n = read(wlvars.read_fd, wlvars.read_buf + wlvars.read_size, wlvars.read_cap - wlvars.read_size);
        if (n > 0){
            wlvars.read_size += (size_t)n;
            if (wlvars.read_size > WAYLAND_CLIPBOARD_LIMIT){
                wayland_clipboard_abort_read();
                return;
            }
            continue;
        }
        if (n == 0){
            wayland_clipboard_finish_read();
            return;
        }
        if (errno == EINTR){
            continue;
        }
        if (errno != EAGAIN && errno != EWOULDBLOCK){
            wayland_clipboard_abort_read();
        }
        return;
    }
}

// Asks the owner of the offer for its text. The reply arrives through the pipe.
internal void
wayland_clipboard_begin_read(Wayland_Offer* offer){
    wayland_clipboard_abort_read();
    if (offer == 0){
        return;
    }
    const char* mime = 0;
    if (offer->utf8){
        mime = "text/plain;charset=utf-8";
    }
    else if (offer->utf8_string){
        mime = "UTF8_STRING";
    }
    else if (offer->plain){
        mime = "text/plain";
    }
    if (mime == 0){
        return;
    }
    int fds[2];
    if (pipe2(fds, O_CLOEXEC) != 0){
        return;
    }
    // Only our end is non-blocking. The other client writes to the other end.
    fcntl(fds[0], F_SETFL, fcntl(fds[0], F_GETFL) | O_NONBLOCK);
    wl_data_offer_receive(offer->offer, mime, fds[1]);
    close(fds[1]);
    wl_display_flush(wlvars.display);
    wlvars.read_fd = fds[0];
    linux_window_watch_fd(wlvars.read_fd, EPOLLIN);
}

internal void
wayland_offer_destroy(Wayland_Offer* offer){
    if (offer != 0){
        wl_data_offer_destroy(offer->offer);
        free(offer);
    }
}

internal void
wayland_offer_mime(void* data, struct wl_data_offer* /*offer*/, const char* mime){
    Wayland_Offer* offer = (Wayland_Offer*)data;
    if (strcmp(mime, "text/plain;charset=utf-8") == 0){
        offer->utf8 = true;
    }
    else if (strcmp(mime, "UTF8_STRING") == 0){
        offer->utf8_string = true;
    }
    else if (strcmp(mime, "text/plain") == 0){
        offer->plain = true;
    }
}

internal void wayland_offer_source_actions(void*, struct wl_data_offer*, u32){}
internal void wayland_offer_action(void*, struct wl_data_offer*, u32){}

internal void
wayland_data_device_data_offer(void* /*data*/, struct wl_data_device* /*device*/, struct wl_data_offer* offer){
    Wayland_Offer* record = (Wayland_Offer*)calloc(1, sizeof(Wayland_Offer));
    if (record == 0){
        wl_data_offer_destroy(offer);
        return;
    }
    record->offer = offer;
    static struct wl_data_offer_listener listener = {};
    listener.offer = wayland_offer_mime;
    listener.source_actions = wayland_offer_source_actions;
    listener.action = wayland_offer_action;
    wl_data_offer_add_listener(offer, &listener, record);
}

// A drag of something over the window brings an offer 5ed does not take.
internal void
wayland_data_device_enter(void* /*data*/, struct wl_data_device* /*device*/, u32 /*serial*/, struct wl_surface* /*surface*/, wl_fixed_t /*x*/, wl_fixed_t /*y*/, struct wl_data_offer* offer){
    if (offer != 0){
        wayland_offer_destroy((Wayland_Offer*)wl_data_offer_get_user_data(offer));
    }
}

internal void wayland_data_device_leave(void*, struct wl_data_device*){}
internal void wayland_data_device_motion(void*, struct wl_data_device*, u32, wl_fixed_t, wl_fixed_t){}
internal void wayland_data_device_drop(void*, struct wl_data_device*){}

// The clipboard has a new owner (or none, when offer is 0).
internal void
wayland_data_device_selection(void* /*data*/, struct wl_data_device* /*device*/, struct wl_data_offer* offer){
    wayland_offer_destroy(wlvars.selection_offer);
    wlvars.selection_offer = 0;
    wayland_clipboard_abort_read();
    if (offer != 0){
        wlvars.selection_offer = (Wayland_Offer*)wl_data_offer_get_user_data(offer);
        wayland_clipboard_begin_read(wlvars.selection_offer);
    }
}

internal void
wayland_clipboard_init(void){
    wlvars.read_fd = -1;
    for (i32 i = 0; i < WAYLAND_MAX_SENDS; i += 1){
        wlvars.sends[i].fd = -1;
    }
    if (wlvars.data_manager == 0 || wlvars.seat == 0){
        return;
    }
    wlvars.data_device = wl_data_device_manager_get_data_device(wlvars.data_manager, wlvars.seat);
    static struct wl_data_device_listener listener = {};
    listener.data_offer = wayland_data_device_data_offer;
    listener.enter = wayland_data_device_enter;
    listener.leave = wayland_data_device_leave;
    listener.motion = wayland_data_device_motion;
    listener.drop = wayland_data_device_drop;
    listener.selection = wayland_data_device_selection;
    wl_data_device_add_listener(wlvars.data_device, &listener, 0);
}

////////////////////////////////
// Writing

internal void
wayland_send_finish(Wayland_Send* send){
    if (send->watched){
        linux_window_unwatch_fd(send->fd);
    }
    close(send->fd);
    free(send->data);
    block_zero_struct(send);
    send->fd = -1;
}

// Writes what the pipes take now. A pipe that is full is watched until it can take more.
internal void
wayland_clipboard_service_sends(void){
    // A reader that went away would raise SIGPIPE.
    struct sigaction ignore_pipe = {};
    struct sigaction old_pipe = {};
    ignore_pipe.sa_handler = SIG_IGN;
    sigaction(SIGPIPE, &ignore_pipe, &old_pipe);
    for (i32 i = 0; i < WAYLAND_MAX_SENDS; i += 1){
        Wayland_Send* send = &wlvars.sends[i];
        if (send->fd < 0){
            continue;
        }
        b32 finished = false;
        while (send->done < send->size){
            ssize_t n = write(send->fd, send->data + send->done, send->size - send->done);
            if (n > 0){
                send->done += (size_t)n;
            }
            else if (n < 0 && errno == EINTR){
                continue;
            }
            else{
                // EAGAIN: wait. Any other error: the reader is gone.
                finished = !(n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK));
                break;
            }
        }
        if (send->done >= send->size){
            finished = true;
        }
        if (finished){
            wayland_send_finish(send);
        }
        else if (!send->watched){
            send->watched = true;
            linux_window_watch_fd(send->fd, EPOLLOUT);
        }
    }
    sigaction(SIGPIPE, &old_pipe, 0);
}

internal void
wayland_source_target(void*, struct wl_data_source*, const char*){}

internal void
wayland_source_send(void* /*data*/, struct wl_data_source* /*source*/, const char* /*mime*/, int32_t fd){
    String_Const_u8 text = linuxvars.clipboard_contents;
    Wayland_Send* slot = 0;
    for (i32 i = 0; i < WAYLAND_MAX_SENDS; i += 1){
        if (wlvars.sends[i].fd < 0){
            slot = &wlvars.sends[i];
            break;
        }
    }
    char* copy = (text.size > 0)?(char*)malloc(text.size):0;
    if (slot == 0 || copy == 0){
        free(copy);
        close(fd);
        return;
    }
    memcpy(copy, text.str, text.size);
    fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK);
    fcntl(fd, F_SETFD, FD_CLOEXEC);
    slot->fd = fd;
    slot->data = copy;
    slot->size = text.size;
    slot->done = 0;
    slot->watched = false;
    wayland_clipboard_service_sends();
}

// Another client took the clipboard.
internal void
wayland_source_cancelled(void* /*data*/, struct wl_data_source* source){
    wl_data_source_destroy(source);
    if (wlvars.data_source == source){
        wlvars.data_source = 0;
        linalloc_clear(&linuxvars.clipboard_arena);
        block_zero_struct(&linuxvars.clipboard_contents);
    }
}

internal void wayland_source_dnd_drop_performed(void*, struct wl_data_source*){}
internal void wayland_source_dnd_finished(void*, struct wl_data_source*){}
internal void wayland_source_action(void*, struct wl_data_source*, u32){}

// 5ed has new clipboard text (linuxvars.clipboard_contents): take the clipboard.
internal void
wayland_window_set_clipboard_owner(void){
    if (wlvars.data_manager == 0 || wlvars.data_device == 0){
        return;
    }
    struct wl_data_source* old_source = wlvars.data_source;
    struct wl_data_source* source = wl_data_device_manager_create_data_source(wlvars.data_manager);
    static struct wl_data_source_listener listener = {};
    listener.target = wayland_source_target;
    listener.send = wayland_source_send;
    listener.cancelled = wayland_source_cancelled;
    listener.dnd_drop_performed = wayland_source_dnd_drop_performed;
    listener.dnd_finished = wayland_source_dnd_finished;
    listener.action = wayland_source_action;
    wl_data_source_add_listener(source, &listener, 0);
    wl_data_source_offer(source, "text/plain;charset=utf-8");
    wl_data_source_offer(source, "text/plain");
    wl_data_source_offer(source, "UTF8_STRING");
    wl_data_source_offer(source, "STRING");
    wl_data_source_offer(source, "TEXT");
    wlvars.data_source = source;
    wl_data_device_set_selection(wlvars.data_device, source, wlvars.input_serial);
    // The old source is replaced by the new one. It is destroyed, so it sends no
    // cancelled event.
    if (old_source != 0){
        wl_data_source_destroy(old_source);
    }
}

// The compositor sends clipboard changes as offers. Nothing is polled.
internal b32
wayland_window_clipboard_needs_poll(void){
    return false;
}

// 5ed asks on its first step. The current offer, if any, is read again.
internal void
wayland_window_request_clipboard(void){
    if (wlvars.selection_offer != 0 && wlvars.read_fd < 0){
        wayland_clipboard_begin_read(wlvars.selection_offer);
    }
}
