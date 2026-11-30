use std::{io, marker::PhantomData, rc::Rc};

use windows_sys::Win32::{
    Foundation::HANDLE,
    System::Threading::{
        AVRT_PRIORITY_HIGH, AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW,
        AvSetMmThreadPriority,
    },
};

#[link(name = "winmm")]
unsafe extern "system" {
    fn timeBeginPeriod(period: u32) -> u32;
    fn timeEndPeriod(period: u32) -> u32;
}

// MMCSS registration belongs to the calling thread and must be reverted there.
pub struct AudioThread {
    task: HANDLE,
    fine_timer: bool,
    _thread_bound: PhantomData<Rc<()>>,
}

impl AudioThread {
    pub fn enter() -> io::Result<Self> {
        let mut index = 0;
        // The name is a Windows scheduling task; the API writes its task index.
        let task =
            unsafe { AvSetMmThreadCharacteristicsW(windows_sys::w!("Pro Audio"), &mut index) };
        if task.is_null() {
            return Err(io::Error::last_os_error());
        }
        // Ask MMCSS to favor the active capture and sender within its audio
        // scheduling budget. Windows retains ownership of CPU scheduling.
        unsafe { AvSetMmThreadPriority(task, AVRT_PRIORITY_HIGH) };
        // Keep finer waits scoped to active audio; restore the request in Drop.
        let fine_timer = unsafe { timeBeginPeriod(1) } == 0;
        Ok(Self {
            task,
            fine_timer,
            _thread_bound: PhantomData,
        })
    }
}

impl Drop for AudioThread {
    fn drop(&mut self) {
        // Both registrations were acquired on this same thread in enter().
        unsafe {
            if self.fine_timer {
                timeEndPeriod(1);
            }
            AvRevertMmThreadCharacteristics(self.task);
        }
    }
}
