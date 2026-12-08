
// TOP

// The platform layer defines these.
void system_mutex_acquire(System_Mutex mutex);
void system_mutex_release(System_Mutex mutex);

Mutex_Lock::Mutex_Lock(System_Mutex m){
    system_mutex_acquire(m);
    this->mutex = m;
}

Mutex_Lock::~Mutex_Lock(){
    system_mutex_release(this->mutex);
}

// BOTTOM

