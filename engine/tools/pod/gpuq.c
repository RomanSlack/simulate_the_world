/* gpuq N: prints the number of a free GPU slot when this gpu-lock is the oldest waiting one.
   Called in place of `seq` by tools/gpu-lock (wrapper /workspace/cargo/bin/seq). One sleeping process
   per waiting job instead of about 18 new ones every poll. Files: /tmp/stw-gpuq/{t.*,g.*,slots,first,lanecap}. */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <dirent.h>
#include <signal.h>
#include <time.h>
#include <sys/file.h>
#include <sys/stat.h>
#define D "/tmp/stw-gpuq"
static int info(int pid,long long*st,int*pp){char p[64],b[2048];snprintf(p,64,"/proc/%d/stat",pid);int f=open(p,O_RDONLY);if(f<0)return 0;int n=read(f,b,2047);close(f);if(n<=0)return 0;b[n]=0;char*r=strrchr(b,')');if(!r)return 0;char s;int ppid;long long v=0;if(sscanf(r+2,"%c %d",&s,&ppid)!=2)return 0;if(s=='Z')return 0;char*t=r+2;for(int i=0;i<19;i++){t=strchr(t,' ');if(!t)return 0;t++;}v=atoll(t);*st=v;*pp=ppid;return 1;}
static int islock(int pid){char p[64],b[1024];snprintf(p,64,"/proc/%d/cmdline",pid);int f=open(p,O_RDONLY);if(f<0)return 0;int n=read(f,b,1023);close(f);if(n<=0)return 0;b[n]=0;if(!strstr(b,"bash")&&strcmp(b,"sh"))return 0;char*a=b+strlen(b)+1;if(a>=b+n)return 0;size_t l=strlen(a);return l>=8&&!strcmp(a+l-8,"gpu-lock");}
static void lane(int pid,char*o){char p[64],b[512];snprintf(p,64,"/proc/%d/cwd",pid);int n=readlink(p,b,511);strcpy(o,"other");if(n<=0)return;b[n]=0;char*w=strstr(b,"/wt");if(!w)return;w=strchr(w+1,'/');if(!w)return;w++;int i=0;while(w[i]&&w[i]!='/'&&i<63){o[i]=w[i];i++;}o[i]=0;if(!i)strcpy(o,"other");}
static int num(const char*f,int d){FILE*x=fopen(f,"r");int v;if(!x)return d;if(fscanf(x,"%d",&v)!=1)v=d;fclose(x);return v;}
static int isfirst(const char*l){FILE*x=fopen(D"/first","r");char b[128];int r=0;if(!x)return 0;while(fscanf(x,"%127s",b)==1)if(!strcmp(b,l))r=1;fclose(x);return r;}
typedef struct{long long st;int pid;int first;char lane[64];}T;
static int cmp(const void*a,const void*b){const T*x=a,*y=b;if(x->first!=y->first)return y->first-x->first;if(x->st!=y->st)return x->st<y->st?-1:1;return x->pid-y->pid;}
/* free main memory of the pod in MB (what is neither program memory nor /dev/shm); -1 if unknown */
static long memfree(void){static char b[16384];long long lim=0,an=0,sh=0;int v1=0;
  int f=open("/sys/fs/cgroup/memory.stat",O_RDONLY);FILE*x=fopen("/sys/fs/cgroup/memory.max","r");
  if(f<0){v1=1;f=open("/sys/fs/cgroup/memory/memory.stat",O_RDONLY);if(x)fclose(x);x=fopen("/sys/fs/cgroup/memory/memory.limit_in_bytes","r");}
  if(f<0||!x){if(f>=0)close(f);if(x)fclose(x);return -1;}
  int ok=fscanf(x,"%lld",&lim);fclose(x);int n=read(f,b,sizeof b-1);close(f);if(ok!=1||n<=0)return -1;b[n]=0;
  char*l=strtok(b,"\n");while(l){long long v;if(sscanf(l,v1?"total_rss %lld":"anon %lld",&v)==1)an=v;if(sscanf(l,v1?"total_shmem %lld":"shmem %lld",&v)==1)sh=v;l=strtok(0,"\n");}
  return an?(long)((lim-an-sh)>>20):-1;}
int main(int c,char**v){
  int n0=c>1?atoi(v[1]):8,me=getppid(),pp;long long st;
  if(c>2){printf("%ld\n",memfree());return 0;}
  if(!islock(me)||!info(me,&st,&pp))return 1;
  while(pp>1&&islock(pp)){long long s2;int p2;if(!info(pp,&s2,&p2))break;me=pp;st=s2;pp=p2;}
  mkdir(D,0777);char my[128],ln[64],tf[128];lane(me,ln);snprintf(tf,128,D"/t.%d",me);snprintf(my,128,D"/.t.%d",me);
  FILE*f=fopen(my,"w");if(!f)return 1;fprintf(f,"%lld %s\n",st,ln);fclose(f);rename(my,tf);
  int par=getppid();
  for(;;){
    long long s3;int p3;if(getppid()!=par||!info(me,&s3,&p3)||s3!=st){unlink(tf);return 1;}
    int g=open(D"/lock",O_CREAT|O_RDWR,0666);
    if(g>=0&&flock(g,LOCK_EX)==0){
      static T q[4096];int k=0;DIR*d=opendir(D);struct dirent*e;
      while(d&&(e=readdir(d))&&k<4096){if(strncmp(e->d_name,"t.",2))continue;int p=atoi(e->d_name+2);char pa[300];snprintf(pa,300,D"/%s",e->d_name);FILE*x=fopen(pa,"r");if(!x)continue;T t;t.pid=p;if(fscanf(x,"%lld %63s",&t.st,t.lane)!=2){fclose(x);continue;}fclose(x);long long s4;int p4;if(!info(p,&s4,&p4)||s4!=t.st){unlink(pa);continue;}t.first=isfirst(t.lane);q[k++]=t;}
      if(d)closedir(d);qsort(q,k,sizeof(T),cmp);
      int n=num(D"/slots",n0),cap=num(D"/lanecap",3);if(n>64)n=64;
      int fr[64],nf=0,nb=0;static char bl[64][64];time_t now=time(0);
      for(int i=1;i<=64;i++){char s[64],gr[64];snprintf(s,64,"/tmp/stw-gpu.slot%d",i);snprintf(gr,64,D"/g.%d",i);
        struct stat a;int recent=stat(gr,&a)==0&&now-a.st_mtime<10;if(recent){FILE*x=fopen(gr,"r");char l0[64];int gp=0;if(x){if(fscanf(x,"%63s %d",l0,&gp)!=2)gp=0;fclose(x);}if(gp>0&&kill(gp,0)!=0)recent=0;}
        if(i>n&&stat(s,&a)!=0)continue;
        int h=open(s,O_CREAT|O_RDWR|O_APPEND|O_CLOEXEC,0666);int fre=0;if(h>=0&&!recent){fre=flock(h,LOCK_EX|LOCK_NB)==0;if(fre)flock(h,LOCK_UN);}if(h>=0)close(h);
        if(fre&&!recent){if(i<=n)fr[nf++]=i;}
        else{FILE*x=fopen(gr,"r");bl[nb][0]=0;if(x){if(fscanf(x,"%63s",bl[nb])!=1)bl[nb][0]=0;fclose(x);}nb++;}}
      /* slots above n that are still running count against n */
      int room=n-nb;if(room>nf)room=nf;
      if(nb>1&&room>0){long mf=memfree();if(mf>=0&&(mf<num(D"/minfree",4500)))room=0;if(num(D"/hold",0))room=0;}
      for(int i=0;i<k&&room>0;i++){int u=0;for(int j=0;j<nb;j++)if(!strcmp(bl[j],q[i].lane))u++;
        if(u>=(q[i].first?cap+2:cap))continue;
        if(q[i].pid==me){char gr[64];snprintf(gr,64,D"/g.%d",fr[0]);FILE*x=fopen(gr,"w");if(x){fprintf(x,"%s %d\n",ln,me);fclose(x);}{double up=0;FILE*u=fopen("/proc/uptime","r");if(u){if(fscanf(u,"%lf",&up)!=1)up=0;fclose(u);}FILE*y=fopen(D"/log","a");if(y){fprintf(y,"%ld %s %.0f\n",(long)now,ln,up-st/100.0);fclose(y);}}unlink(tf);printf("%d\n",fr[0]);fflush(stdout);return 0;}
        break;}
    }
    if(g>=0)close(g);
    usleep(1000000);
  }
}
